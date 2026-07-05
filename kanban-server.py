#!/usr/bin/env python3
"""
Bytescape Kanban Server
Serves the kanban viewer and provides REST API for card operations.
Used by Control Tower and Agent Mission Control.
"""

import json
import os
import sys
from http.server import HTTPServer, SimpleHTTPRequestHandler
from urllib.parse import urlparse, parse_qs
import threading
import time

PORT = int(os.environ.get('KANBAN_PORT', 8472))
BOARD_FILE = os.path.join(os.path.dirname(__file__), '.kanban', 'data.json')
ACTIONS_FILE = os.path.join(os.path.dirname(__file__), '.kanban', 'actions.json')

def load_board():
    with open(BOARD_FILE, 'r') as f:
        return json.load(f)

def save_board(data):
    with open(BOARD_FILE, 'w') as f:
        json.dump(data, f, indent=2)

def load_actions():
    if os.path.exists(ACTIONS_FILE):
        with open(ACTIONS_FILE, 'r') as f:
            return json.load(f)
    return {'dispatch_requests': [], 'status_updates': []}

def save_actions(data):
    with open(ACTIONS_FILE, 'w') as f:
        json.dump(data, f, indent=2)

def find_card(board_data, card_id):
    cards = board_data.get('data', {}).get('cards', [])
    archived = board_data.get('data', {}).get('archived_cards', [])
    for c in cards + archived:
        if c.get('id') == card_id or str(c.get('card_number')) == str(card_id):
            return c
    return None

def find_column(board_data, name=None, col_id=None):
    columns = board_data.get('data', {}).get('columns', [])
    for col in columns:
        if col_id and col.get('id') == col_id:
            return col
        if name and col.get('name', '').lower() == name.lower():
            return col
    return None

def get_next_column(board_data, current_col_name):
    columns = sorted(board_data.get('data', {}).get('columns', []),
                     key=lambda c: c.get('position', 0))
    for i, col in enumerate(columns):
        if col.get('name', '').lower() == current_col_name.lower():
            if i + 1 < len(columns):
                return columns[i + 1]
    return None

def get_prev_column(board_data, current_col_name):
    columns = sorted(board_data.get('data', {}).get('columns', []),
                     key=lambda c: c.get('position', 0))
    for i, col in enumerate(columns):
        if col.get('name', '').lower() == current_col_name.lower():
            if i - 1 >= 0:
                return columns[i - 1]
    return None


class KanbanHandler(SimpleHTTPRequestHandler):
    def do_GET(self):
        parsed = urlparse(self.path)

        if parsed.path == '/' or parsed.path == '/kanban-viewer.html':
            self.path = '/kanban-viewer.html'
            return super().do_GET()

        if parsed.path == '/api/board':
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Access-Control-Allow-Origin', '*')
            self.end_headers()
            board = load_board()
            self.wfile.write(json.dumps(board).encode())
            return

        if parsed.path == '/api/actions':
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Access-Control-Allow-Origin', '*')
            self.end_headers()
            actions = load_actions()
            self.wfile.write(json.dumps(actions).encode())
            return

        return super().do_GET()

    def do_POST(self):
        parsed = urlparse(self.path)
        content_length = int(self.headers.get('Content-Length', 0))
        body = json.loads(self.rfile.read(content_length)) if content_length > 0 else {}

        if parsed.path == '/api/move-card':
            self.handle_move_card(body)
        elif parsed.path == '/api/update-card':
            self.handle_update_card(body)
        elif parsed.path == '/api/archive-card':
            self.handle_archive_card(body)
        elif parsed.path == '/api/dispatch':
            self.handle_dispatch(body)
        elif parsed.path == '/api/status':
            self.handle_status_update(body)
        else:
            self.send_error(404)

    def handle_move_card(self, body):
        card_id = body.get('card_id')
        column_name = body.get('column')

        board = load_board()
        card = find_card(board, card_id)
        if not card:
            self.send_json(404, {'error': 'Card not found'})
            return

        target_col = find_column(board, name=column_name)
        if not target_col:
            self.send_json(404, {'error': f'Column "{column_name}" not found'})
            return

        # Map column names to kanban-mcp valid statuses
        STATUS_MAP = {
            'backlog': 'Todo',
            'todo': 'Todo',
            'in progress': 'InProgress',
            'blocked': 'Blocked',
            'review': 'InProgress',
            'done': 'Done',
        }

        card['column_id'] = target_col['id']
        card['status'] = STATUS_MAP.get(column_name.lower(), column_name)
        card['updated_at'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())

        if column_name.lower() == 'done':
            card['completed_at'] = card['updated_at']

        save_board(board)
        self.send_json(200, {'ok': True, 'card': card})

    def handle_update_card(self, body):
        card_id = body.get('card_id')
        updates = body.get('updates', {})

        board = load_board()
        card = find_card(board, card_id)
        if not card:
            self.send_json(404, {'error': 'Card not found'})
            return

        for key in ['title', 'description', 'priority', 'points', 'due_date']:
            if key in updates:
                card[key] = updates[key]

        card['updated_at'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
        save_board(board)
        self.send_json(200, {'ok': True, 'card': card})

    def handle_archive_card(self, body):
        card_id = body.get('card_id')

        board = load_board()
        data = board.get('data', {})
        cards = data.get('cards', [])
        archived = data.get('archived_cards', [])

        card = None
        for i, c in enumerate(cards):
            if c.get('id') == card_id or str(c.get('card_number')) == str(card_id):
                card = cards.pop(i)
                break

        if not card:
            self.send_json(404, {'error': 'Card not found'})
            return

        card['archived_at'] = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
        archived.append(card)
        data['cards'] = cards
        data['archived_cards'] = archived
        board['data'] = data

        save_board(board)
        self.send_json(200, {'ok': True})

    def handle_dispatch(self, body):
        card_id = body.get('card_id')
        agent = body.get('agent', 'backend-executor')
        notes = body.get('notes', '')

        actions = load_actions()
        actions['dispatch_requests'].append({
            'card_id': card_id,
            'agent': agent,
            'notes': notes,
            'status': 'pending',
            'created_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
        })
        save_actions(actions)
        self.send_json(200, {'ok': True})

    def handle_status_update(self, body):
        card_id = body.get('card_id')
        status = body.get('status')
        message = body.get('message', '')

        actions = load_actions()
        actions['status_updates'].append({
            'card_id': card_id,
            'status': status,
            'message': message,
            'created_at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
        })
        save_actions(actions)
        self.send_json(200, {'ok': True})

    def send_json(self, code, data):
        self.send_response(code)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Access-Control-Allow-Origin', '*')
        self.end_headers()
        self.wfile.write(json.dumps(data).encode())

    def do_OPTIONS(self):
        self.send_response(200)
        self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Access-Control-Allow-Methods', 'GET, POST, OPTIONS')
        self.send_header('Access-Control-Allow-Headers', 'Content-Type')
        self.end_headers()

    def log_message(self, format, *args):
        if '/api/' in str(args[0]):
            print(f"[API] {args[0]}")


if __name__ == '__main__':
    os.chdir(os.path.dirname(os.path.abspath(__file__)))
    server = HTTPServer(('0.0.0.0', PORT), KanbanHandler)
    print(f"Kanban server running on http://localhost:{PORT}")
    print(f"Board file: {BOARD_FILE}")
    server.serve_forever()