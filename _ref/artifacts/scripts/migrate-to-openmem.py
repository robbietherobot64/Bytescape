#!/usr/bin/env python3
"""Migrate Magic Context memories to open-mem database."""

import json
import sqlite3
import uuid
from datetime import datetime

# Paths
MC_EXPORT = '/home/korendian/Bytescape/magic-context-memories-export.json'
OM_DB = '/home/korendian/Bytescape/.open-mem/memory.db'
PROJECT_PATH = '/home/korendian/Bytescape'

# Map Magic Context categories to open-mem observation types
CATEGORY_TO_TYPE = {
    'ARCHITECTURE_DECISIONS': 'decision',
    'KNOWN_ISSUES': 'bugfix',
    'WORKFLOW_RULES': 'decision',
    'CONFIG_DEFAULTS': 'discovery',
    'NAMING_CONVENTIONS': 'discovery',
    'ENVIRONMENT': 'discovery',
    'CONSTRAINTS': 'decision',
    'USER_PREFERENCES': 'decision',
    'USER_DIRECTIVES': 'decision',
}

def migrate():
    # Load exported memories
    with open(MC_EXPORT, 'r') as f:
        memories = json.load(f)
    
    print(f"Loaded {len(memories)} memories from Magic Context export")
    
    # Connect to open-mem database
    conn = sqlite3.connect(OM_DB)
    cursor = conn.cursor()
    
    # Create a migration session
    session_id = str(uuid.uuid4())
    now = datetime.utcnow().isoformat() + 'Z'
    cursor.execute("""
        INSERT INTO sessions (id, project_path, started_at, status)
        VALUES (?, ?, ?, 'completed')
    """, (session_id, PROJECT_PATH, now))
    
    migrated = 0
    skipped = 0
    
    for mem in memories:
        try:
            # Get the category and map to observation type
            category = mem.get('category', 'discovery')
            obs_type = CATEGORY_TO_TYPE.get(category, 'discovery')
            
            # Build the observation
            obs_id = str(uuid.uuid4())
            title = mem.get('content', '')[:80] if mem.get('content') else mem.get('title', 'Untitled')
            if len(title) > 80:
                title = title[:77] + '...'
            
            subtitle = category
            narrative = mem.get('content', '')
            facts = json.dumps([])
            concepts = json.dumps([category.lower()])
            files_read = json.dumps([])
            files_modified = json.dumps([])
            raw_output = mem.get('content', '')
            tool_name = 'migration'
            importance = 3
            
            # Skip empty or very short memories
            if not narrative or len(narrative.strip()) < 10:
                skipped += 1
                continue
            
            cursor.execute("""
                INSERT INTO observations 
                (id, session_id, type, title, subtitle, facts, narrative, concepts, 
                 files_read, files_modified, raw_tool_output, tool_name, token_count, 
                 discovery_tokens, importance, scope, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'project', ?)
            """, (
                obs_id, session_id, obs_type, title, subtitle, facts, narrative,
                concepts, files_read, files_modified, raw_output, tool_name,
                len(narrative.split()), len(raw_output.split()), importance, now
            ))
            migrated += 1
            
        except Exception as e:
            print(f"Error migrating memory {mem.get('id')}: {e}")
            skipped += 1
    
    # Update session observation count
    cursor.execute("""
        UPDATE sessions SET observation_count = ? WHERE id = ?
    """, (migrated, session_id))
    
    conn.commit()
    conn.close()
    
    print(f"Migration complete: {migrated} migrated, {skipped} skipped")
    print(f"Session ID: {session_id}")

if __name__ == '__main__':
    migrate()
