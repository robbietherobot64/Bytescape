import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { usePeerStore } from '../store';
import type { PeerInfo, PeerConnectResult } from '../types';

/**
 * Custom hook to manage P2P peer presence and connectivity polling.
 * Must be mounted at the top level of the application to ensure it runs
 * regardless of the active screen.
 */
export function useP2pKeepalive() {
  // ─── Global P2P peer-connected listener ────────────────────
  // When a remote peer connects TO us, the backend emits "peer-connected".
  useEffect(() => {
    const { setPeerStatus } = usePeerStore.getState();
    const unlisten = listen<{ node_id: string; username?: string; online?: boolean }>(
      'peer-connected',
      (event) => {
        const { node_id } = event.payload;
        console.log('[P2P] Global: inbound peer connection from', node_id);
        setPeerStatus(node_id, 'online');
      }
    );
    return () => { unlisten.then(fn => fn()); };
  }, []);

  // ─── Background P2P keepalive ──────────────────────────────
  // Every 90 seconds, check connectivity to all known peers so the status
  // stays fresh even when the user isn't on the Social screen.
  useEffect(() => {
    const interval = setInterval(async () => {
      try {
        const peers = await invoke<PeerInfo[]>('list_peers');
        const { setPeerStatus } = usePeerStore.getState();
        
        await Promise.allSettled(peers.map(async (peer) => {
          try {
            const result = await invoke<PeerConnectResult>(
              'check_peer_connectivity',
              { nodeId: peer.node_id }
            );
            setPeerStatus(peer.node_id, result.online ? 'online' : 'offline');
          } catch {
            setPeerStatus(peer.node_id, 'offline');
          }
        }));
      } catch {
        // list_peers failed — node not initialized yet, skip
      }
    }, 90_000);
    return () => clearInterval(interval);
  }, []);
}
