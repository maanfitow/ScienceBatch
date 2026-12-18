import { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import i18n from '../i18n';
import { translateBackendError } from '../i18n/backendMessages';
import type {
  CommentDraftTarget,
  CommentsStore,
  CommentThread,
  CommentThreadStatus,
} from '../types/comments';

const FOCUS_REFRESH_THROTTLE_MS = 800;

function normalizeRootPath(root: string | null | undefined): string | null {
  if (!root) return null;
  const slashed = root.replace(/\\/g, '/');
  const trimmed = slashed === '/' ? '/' : slashed.replace(/\/+$/, '');
  if (!trimmed) return null;
  return trimmed.replace(/^[A-Za-z]:/, (drive) => drive.toLowerCase());
}

/**
 * Converts an absolute or project-local file path into a normalized POSIX path relative to `projectRoot`.
 * Returns `null` when `projectRoot` or `filePath` is missing, or when `filePath` lies outside `projectRoot`.
 */
export function toProjectRelativePath(
  projectRoot: string | null,
  filePath: string | null,
): string | null {
  if (!projectRoot || !filePath) return null;

  const rootNorm = projectRoot.replace(/\\/g, '/').replace(/\/+$/, '') || (projectRoot.startsWith('/') ? '/' : '');
  const fileNorm = filePath.replace(/\\/g, '/').replace(/\/+$/, '');
  if (!rootNorm || !fileNorm) return null;

  const isAbsolute = fileNorm.startsWith('/') || /^[A-Za-z]:\//.test(fileNorm);
  if (!isAbsolute) {
    const cleaned = fileNorm.replace(/^(?:\.\/)+/, '');
    if (!cleaned || cleaned === '.' || cleaned === '..' || cleaned.startsWith('../')) {
      return null;
    }
    return cleaned;
  }

  const normalizeDrive = (value: string) =>
    value.replace(/^[A-Za-z]:/, (drive) => drive.toLowerCase());
  const rootCompare = normalizeDrive(rootNorm);
  const fileCompare = normalizeDrive(fileNorm);
  const prefix = rootCompare === '/' ? '/' : `${rootCompare}/`;

  if (fileCompare === rootCompare || !fileCompare.startsWith(prefix)) {
    return null;
  }

  const relative = fileNorm.slice(prefix.length).replace(/^\/+/, '');
  return relative || null;
}

export interface CreateCommentThreadInput {
  filePath: string;
  startLine: number;
  endLine?: number;
  startColumn?: number;
  endColumn?: number;
  quote?: string;
  contentOverride?: string;
  body: string;
}

export interface UseCommentsOptions {
  projectRoot: string | null;
  configuredAuthor?: string;
}

export function useComments({ projectRoot, configuredAuthor }: UseCommentsOptions) {
  const [threads, setThreads] = useState<CommentThread[]>([]);
  const [isLoading, setIsLoading] = useState<boolean>(false);
  const [activeThreadId, setActiveThreadId] = useState<string | null>(null);
  const [draftTarget, setDraftTarget] = useState<CommentDraftTarget | null>(null);
  const [defaultAuthor, setDefaultAuthor] = useState<string>('');

  const projectRootRef = useRef<string | null>(projectRoot);
  projectRootRef.current = projectRoot;
  const loadRequestIdRef = useRef<number>(0);
  const lastFocusRefreshRef = useRef<number>(0);

  const effectiveAuthor = useMemo(() => {
    const configured = (configuredAuthor ?? '').trim();
    if (configured) return configured;
    const resolved = defaultAuthor.trim();
    return resolved || 'Author';
  }, [configuredAuthor, defaultAuthor]);

  const resolvedAuthorParam = useMemo(() => {
    const configured = (configuredAuthor ?? '').trim();
    if (configured) return configured;
    const resolved = defaultAuthor.trim();
    return resolved || undefined;
  }, [configuredAuthor, defaultAuthor]);

  const upsertThread = useCallback((updated: CommentThread) => {
    setThreads((prev) => {
      const exists = prev.some((item) => item.id === updated.id);
      if (exists) {
        return prev.map((item) => (item.id === updated.id ? updated : item));
      }
      return [...prev, updated];
    });
  }, []);

  const refreshComments = useCallback(async () => {
    const root = projectRootRef.current;
    if (!root || !isTauri()) {
      if (!root) {
        setThreads([]);
        setIsLoading(false);
      }
      return;
    }

    const requestId = ++loadRequestIdRef.current;
    setIsLoading(true);
    try {
      const store = await invoke<CommentsStore>('list_project_comments', {
        projectRoot: root,
        filePath: null,
        status: null,
      });
      if (loadRequestIdRef.current !== requestId || projectRootRef.current !== root) {
        return;
      }
      setThreads(Array.isArray(store?.threads) ? store.threads : []);
    } catch (err) {
      if (loadRequestIdRef.current !== requestId || projectRootRef.current !== root) {
        return;
      }
      toast.error(i18n.t('errors:comments.loadFailed'), {
        description: translateBackendError(err),
      });
    } finally {
      if (loadRequestIdRef.current === requestId) {
        setIsLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    const requestId = ++loadRequestIdRef.current;
    setThreads([]);
    setActiveThreadId(null);
    setDraftTarget(null);
    setDefaultAuthor('');

    if (!projectRoot || !isTauri()) {
      setIsLoading(false);
      return;
    }

    setIsLoading(true);
    void Promise.allSettled([
      invoke<CommentsStore>('list_project_comments', {
        projectRoot,
        filePath: null,
        status: null,
      }),
      invoke<string>('get_default_comment_author', { projectRoot }),
    ]).then(([commentsResult, authorResult]) => {
      if (loadRequestIdRef.current !== requestId || projectRootRef.current !== projectRoot) {
        return;
      }
      if (commentsResult.status === 'fulfilled') {
        const nextThreads = commentsResult.value?.threads;
        setThreads(Array.isArray(nextThreads) ? nextThreads : []);
      } else {
        toast.error(i18n.t('errors:comments.loadFailed'), {
          description: translateBackendError(commentsResult.reason),
        });
      }
      if (authorResult.status === 'fulfilled' && typeof authorResult.value === 'string') {
        setDefaultAuthor(authorResult.value.trim());
      }
      setIsLoading(false);
    });
  }, [projectRoot]);

  useEffect(() => {
    if (!projectRoot || !isTauri()) return;
    let disposed = false;
    let unlisten: UnlistenFn | undefined;
    const expectedRoot = normalizeRootPath(projectRoot);

    void listen<{ projectRoot?: string }>('project-comments-changed', (event) => {
      if (disposed) return;
      const eventRoot = normalizeRootPath(event.payload?.projectRoot);
      if (eventRoot && expectedRoot && eventRoot === expectedRoot) {
        void refreshComments();
      }
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [projectRoot, refreshComments]);

  useEffect(() => {
    if (!projectRoot || !isTauri()) return;
    const handleWindowFocus = () => {
      const now = Date.now();
      if (now - lastFocusRefreshRef.current < FOCUS_REFRESH_THROTTLE_MS) {
        return;
      }
      lastFocusRefreshRef.current = now;
      void refreshComments();
    };
    window.addEventListener('focus', handleWindowFocus);
    return () => window.removeEventListener('focus', handleWindowFocus);
  }, [projectRoot, refreshComments]);

  const openCount = useMemo(
    () => threads.filter((thread) => thread.status === 'open').length,
    [threads],
  );

  const threadsForFile = useCallback(
    (relPath: string | null): CommentThread[] => {
      if (!relPath) return [];
      const normalized = relPath.replace(/\\/g, '/').replace(/^(?:\.\/)+/, '');
      return threads.filter((thread) => thread.filePath === normalized);
    },
    [threads],
  );

  const openNewCommentDraft = useCallback((target: CommentDraftTarget) => {
    setDraftTarget(target);
  }, []);

  const cancelDraft = useCallback(() => {
    setDraftTarget(null);
  }, []);

  const createThread = useCallback(
    async (input: CreateCommentThreadInput): Promise<CommentThread | null> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return null;
      try {
        const created = await invoke<CommentThread>('create_comment_thread', {
          projectRoot: root,
          filePath: input.filePath,
          startLine: input.startLine,
          endLine: input.endLine ?? input.startLine,
          startColumn: input.startColumn ?? null,
          endColumn: input.endColumn ?? null,
          quote: input.quote ?? null,
          contentOverride: input.contentOverride ?? null,
          author: resolvedAuthorParam ?? null,
          authorKind: 'user',
          body: input.body,
        });
        if (projectRootRef.current === root) {
          upsertThread(created);
          setDraftTarget(null);
          setActiveThreadId(created.id);
        }
        return created;
      } catch (err) {
        toast.error(i18n.t('errors:comments.createFailed'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [resolvedAuthorParam, upsertThread],
  );

  const replyThread = useCallback(
    async (threadId: string, body: string): Promise<CommentThread | null> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return null;
      try {
        const updated = await invoke<CommentThread>('reply_comment_thread', {
          projectRoot: root,
          threadId,
          author: resolvedAuthorParam ?? null,
          authorKind: 'user',
          body,
        });
        if (projectRootRef.current === root) {
          upsertThread(updated);
        }
        return updated;
      } catch (err) {
        toast.error(i18n.t('errors:comments.replyFailed'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [resolvedAuthorParam, upsertThread],
  );

  const editMessage = useCallback(
    async (threadId: string, messageId: string, body: string): Promise<CommentThread | null> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return null;
      try {
        const updated = await invoke<CommentThread>('edit_comment_message', {
          projectRoot: root,
          threadId,
          messageId,
          body,
        });
        if (projectRootRef.current === root) {
          upsertThread(updated);
        }
        return updated;
      } catch (err) {
        toast.error(i18n.t('errors:comments.editFailed'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [upsertThread],
  );

  const setThreadStatus = useCallback(
    async (threadId: string, status: CommentThreadStatus): Promise<CommentThread | null> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return null;
      try {
        const updated = await invoke<CommentThread>('set_comment_thread_status', {
          projectRoot: root,
          threadId,
          status,
        });
        if (projectRootRef.current === root) {
          upsertThread(updated);
        }
        return updated;
      } catch (err) {
        toast.error(i18n.t('errors:comments.statusFailed'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [upsertThread],
  );

  const deleteThread = useCallback(async (threadId: string): Promise<boolean> => {
    const root = projectRootRef.current;
    if (!root || !isTauri()) return false;
    try {
      await invoke<void>('delete_comment_thread', {
        projectRoot: root,
        threadId,
      });
      if (projectRootRef.current === root) {
        setThreads((prev) => prev.filter((item) => item.id !== threadId));
        setActiveThreadId((prev) => (prev === threadId ? null : prev));
      }
      return true;
    } catch (err) {
      toast.error(i18n.t('errors:comments.deleteFailed'), {
        description: translateBackendError(err),
      });
      return false;
    }
  }, []);

  const deleteMessage = useCallback(
    async (threadId: string, messageId: string): Promise<CommentThread | null | undefined> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return undefined;
      try {
        const updated = await invoke<CommentThread | null>('delete_comment_message', {
          projectRoot: root,
          threadId,
          messageId,
        });
        if (projectRootRef.current === root) {
          if (updated) {
            upsertThread(updated);
          } else {
            setThreads((prev) => prev.filter((item) => item.id !== threadId));
            setActiveThreadId((prev) => (prev === threadId ? null : prev));
          }
        }
        return updated;
      } catch (err) {
        toast.error(i18n.t('errors:comments.deleteFailed'), {
          description: translateBackendError(err),
        });
        return undefined;
      }
    },
    [upsertThread],
  );

  const reconcileFile = useCallback(
    async (filePath: string, content: string, persist = false): Promise<CommentThread[]> => {
      const root = projectRootRef.current;
      if (!root || !isTauri()) return [];
      const normalized = filePath.replace(/\\/g, '/').replace(/^(?:\.\/)+/, '');
      try {
        const reconciled = await invoke<CommentThread[]>('reconcile_project_comments', {
          projectRoot: root,
          filePath: normalized,
          content,
          persist,
        });
        if (projectRootRef.current === root && Array.isArray(reconciled)) {
          const byId = new Map(reconciled.map((item) => [item.id, item]));
          setThreads((prev) =>
            prev.map((existing) => byId.get(existing.id) ?? existing),
          );
        }
        return Array.isArray(reconciled) ? reconciled : [];
      } catch (err) {
        if (persist) {
          toast.error(i18n.t('errors:comments.reconcileFailed'), {
            description: translateBackendError(err),
          });
        } else {
          console.warn('In-memory comment reconciliation failed:', err);
        }
        return [];
      }
    },
    [],
  );

  return {
    threads,
    isLoading,
    activeThreadId,
    setActiveThreadId,
    draftTarget,
    effectiveAuthor,
    openCount,
    threadsForFile,
    refreshComments,
    openNewCommentDraft,
    cancelDraft,
    createThread,
    replyThread,
    editMessage,
    setThreadStatus,
    deleteThread,
    deleteMessage,
    reconcileFile,
  };
}

export type UseCommentsResult = ReturnType<typeof useComments>;
