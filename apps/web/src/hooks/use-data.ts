import { useEffect, useRef, useState } from 'preact/hooks';

import { api } from '../services/api-client';

export function useData<T>(path: string | null, pollMs = 0) {
  const loadedPath = useRef<string | null>(null);
  const workspaceGeneration = useRef(0);
  const [data, setData] = useState<T>();
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [version, setVersion] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  const [updatedAt, setUpdatedAt] = useState<number>();
  useEffect(() => {
    const listener = () => setVersion((v) => v + 1);
    const workspaceChanged = () => {
      workspaceGeneration.current += 1;
      loadedPath.current = null;
      setData(undefined);
      setError('');
      setUpdatedAt(undefined);
      setLoading(true);
      setVersion((v) => v + 1);
    };
    window.addEventListener('purrsonnel:refresh', listener);
    window.addEventListener('purrsonnel:workspace-changed', workspaceChanged);
    return () => {
      window.removeEventListener('purrsonnel:refresh', listener);
      window.removeEventListener('purrsonnel:workspace-changed', workspaceChanged);
    };
  }, []);
  useEffect(() => {
    if (!path || !pollMs) return;
    const timer = setInterval(() => {
      if (document.visibilityState !== 'hidden') setVersion((v) => v + 1);
    }, pollMs);
    return () => clearInterval(timer);
  }, [path, pollMs]);
  useEffect(() => {
    let alive = true;
    const generation = workspaceGeneration.current;
    if (!path) {
      setLoading(false);
      setRefreshing(false);
      setData(undefined);
      setUpdatedAt(undefined);
      return;
    }
    setLoading(loadedPath.current !== path);
    setRefreshing(true);
    setError('');
    api<T>(path)
      .then((v) => {
        if (alive && generation === workspaceGeneration.current) {
          loadedPath.current = path;
          setData(v);
          setUpdatedAt(Date.now());
        }
      })
      .catch((e) => {
        if (alive && generation === workspaceGeneration.current) setError(e.message);
      })
      .finally(() => {
        if (alive && generation === workspaceGeneration.current) {
          setLoading(false);
          setRefreshing(false);
        }
      });
    return () => {
      alive = false;
    };
  }, [path, version]);
  return { data, error, loading, refreshing, updatedAt, reload: () => setVersion((v) => v + 1) };
}
