import { useEffect } from 'react';
import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { usePlayer } from '@/state/player';

const ENDPOINT = 'wss://aveu.syrrnight.workers.dev/ws/listeners';
const PING_MS = 30_000;
const TIMEOUT_MS = 10_000;

export const useListeningSettings = create<{ enabled: boolean; setEnabled: (enabled: boolean) => void }>()(
  persist((set) => ({ enabled: false, setEnabled: (enabled) => set({ enabled }) }), { name: 'aveu:listening-consent' }),
);

export function useLiveListening() {
  const enabled = useListeningSettings((state) => state.enabled);
  const playing = usePlayer((state) => state.status === 'playing');
  useEffect(() => {
    if (!enabled || !playing || !import.meta.env.PROD) return;

    let socket: WebSocket | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let retryMs = 5_000;
    let disposed = false;

    function connect() {
      const connection = new WebSocket(ENDPOINT);
      socket = connection;
      timer = setTimeout(() => connection.close(), TIMEOUT_MS);

      function ping() {
        if (connection.readyState !== WebSocket.OPEN) return;
        connection.send('ping');
        timer = setTimeout(() => connection.close(), TIMEOUT_MS);
      }

      connection.onopen = () => {
        clearTimeout(timer);
        ping();
      };
      connection.onmessage = ({ data }) => {
        if (data !== 'pong') return;
        clearTimeout(timer);
        timer = setTimeout(() => {
          retryMs = 5_000;
          ping();
        }, PING_MS);
      };
      connection.onclose = () => {
        clearTimeout(timer);
        if (disposed) return;
        timer = setTimeout(connect, retryMs);
        retryMs = Math.min(retryMs * 2, 60_000);
      };
    }

    connect();
    return () => {
      disposed = true;
      clearTimeout(timer);
      socket?.close();
    };
  }, [enabled, playing]);
}
