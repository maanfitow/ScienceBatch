import React, { useState, useEffect, useMemo, useRef, useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import {
  MessageSquareText,
  Plus,
  RefreshCw,
  X,
  CheckCircle2,
  RotateCcw,
  Trash2,
  Pencil,
  Reply,
  Bot,
  AlertTriangle,
  CornerDownRight,
} from 'lucide-react';
import { getIntlLocale } from '../../i18n';
import type { UseCommentsResult } from '../../hooks/useComments';
import type { CommentThread, CommentThreadStatus } from '../../types/comments';

type ScopeFilter = 'file' | 'all';
type StatusFilter = CommentThreadStatus | 'all';

interface CommentsPanelProps {
  comments: UseCommentsResult;
  projectRoot: string | null;
  activeRelativeFilePath: string | null;
  activeSourceCode: string;
  hasActiveSourceEditor: boolean;
  onRequestAddComment: () => void;
  onJumpToThread: (thread: CommentThread) => void;
  onClose?: () => void;
}

function formatLineRange(startLine: number, endLine: number): string {
  return endLine > startLine ? `L${startLine}–${endLine}` : `L${startLine}`;
}

function formatCommentTimestamp(iso: string, locale: string): string {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return iso;
  try {
    return new Intl.DateTimeFormat(locale, {
      dateStyle: 'short',
      timeStyle: 'short',
    }).format(parsed);
  } catch {
    return parsed.toLocaleString();
  }
}

export const CommentsPanel: React.FC<CommentsPanelProps> = ({
  comments,
  projectRoot,
  activeRelativeFilePath,
  activeSourceCode,
  hasActiveSourceEditor,
  onRequestAddComment,
  onJumpToThread,
  onClose,
}) => {
  const { t, i18n } = useTranslation(['sidebar', 'common']);
  const intlLocale = getIntlLocale(i18n.language);

  const [scope, setScope] = useState<ScopeFilter>('all');
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('open');

  // Draft composer state
  const [draftBody, setDraftBody] = useState('');
  const [isSubmittingDraft, setIsSubmittingDraft] = useState(false);
  const draftTextareaRef = useRef<HTMLTextAreaElement | null>(null);

  // Reply composer state (keyed by threadId)
  const [replyingThreadId, setReplyingThreadId] = useState<string | null>(null);
  const [replyBody, setReplyBody] = useState('');
  const [isSubmittingReply, setIsSubmittingReply] = useState(false);

  // Inline message edit state
  const [editingMessage, setEditingMessage] = useState<{ threadId: string; messageId: string } | null>(null);
  const [editBody, setEditBody] = useState('');
  const [isSubmittingEdit, setIsSubmittingEdit] = useState(false);

  // Inline thread delete confirmation state
  const [confirmDeleteThreadId, setConfirmDeleteThreadId] = useState<string | null>(null);
  const [busyThreadId, setBusyThreadId] = useState<string | null>(null);

  const threadRefs = useRef<Map<string, HTMLElement>>(new Map());
  const prevActiveThreadIdRef = useRef<string | null>(null);

  // Focus draft textarea when a new draft target opens
  useEffect(() => {
    if (comments.draftTarget) {
      setDraftBody('');
      window.requestAnimationFrame(() => {
        draftTextareaRef.current?.focus();
      });
    }
  }, [comments.draftTarget]);

  // When an external selection sets activeThreadId, ensure filters don't hide it and scroll into view
  useEffect(() => {
    const activeId = comments.activeThreadId;
    if (!activeId || activeId === prevActiveThreadIdRef.current) {
      prevActiveThreadIdRef.current = activeId;
      return;
    }
    prevActiveThreadIdRef.current = activeId;

    const targetThread = comments.threads.find((item) => item.id === activeId);
    if (!targetThread) return;

    if (statusFilter !== 'all' && targetThread.status !== statusFilter) {
      setStatusFilter('all');
    }
    if (scope === 'file' && activeRelativeFilePath && targetThread.filePath !== activeRelativeFilePath) {
      setScope('all');
    }

    window.requestAnimationFrame(() => {
      const element = threadRefs.current.get(activeId);
      element?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    });
  }, [comments.activeThreadId, comments.threads, statusFilter, scope, activeRelativeFilePath]);

  const filteredThreads = useMemo(() => {
    return comments.threads
      .filter((thread) => {
        if (scope === 'file') {
          if (!activeRelativeFilePath || thread.filePath !== activeRelativeFilePath) {
            return false;
          }
        }
        if (statusFilter !== 'all' && thread.status !== statusFilter) {
          return false;
        }
        return true;
      })
      .sort((a, b) => {
        if (a.status !== b.status) {
          return a.status === 'open' ? -1 : 1;
        }
        if (a.filePath !== b.filePath) {
          return a.filePath.localeCompare(b.filePath);
        }
        return a.anchor.startLine - b.anchor.startLine;
      });
  }, [comments.threads, scope, statusFilter, activeRelativeFilePath]);

  const handleSubmitDraft = useCallback(async () => {
    const target = comments.draftTarget;
    const trimmed = draftBody.trim();
    if (!target || !trimmed || isSubmittingDraft) return;

    setIsSubmittingDraft(true);
    try {
      const contentOverride =
        activeRelativeFilePath && target.filePath === activeRelativeFilePath
          ? activeSourceCode
          : undefined;
      const created = await comments.createThread({
        filePath: target.filePath,
        startLine: target.startLine,
        endLine: target.endLine,
        startColumn: target.startColumn,
        endColumn: target.endColumn,
        quote: target.quote,
        contentOverride,
        body: trimmed,
      });
      if (created) {
        setDraftBody('');
        if (statusFilter === 'resolved') {
          setStatusFilter('open');
        }
      }
    } finally {
      setIsSubmittingDraft(false);
    }
  }, [
    comments,
    draftBody,
    isSubmittingDraft,
    activeRelativeFilePath,
    activeSourceCode,
    statusFilter,
  ]);

  const handleSubmitReply = useCallback(
    async (threadId: string) => {
      const trimmed = replyBody.trim();
      if (!trimmed || isSubmittingReply) return;
      setIsSubmittingReply(true);
      try {
        const updated = await comments.replyThread(threadId, trimmed);
        if (updated) {
          setReplyBody('');
          setReplyingThreadId(null);
        }
      } finally {
        setIsSubmittingReply(false);
      }
    },
    [comments, replyBody, isSubmittingReply],
  );

  const handleSubmitEdit = useCallback(async () => {
    if (!editingMessage || isSubmittingEdit) return;
    const trimmed = editBody.trim();
    if (!trimmed) return;
    setIsSubmittingEdit(true);
    try {
      const updated = await comments.editMessage(
        editingMessage.threadId,
        editingMessage.messageId,
        trimmed,
      );
      if (updated) {
        setEditingMessage(null);
        setEditBody('');
      }
    } finally {
      setIsSubmittingEdit(false);
    }
  }, [comments, editBody, editingMessage, isSubmittingEdit]);

  const handleToggleStatus = useCallback(
    async (thread: CommentThread) => {
      if (busyThreadId) return;
      setBusyThreadId(thread.id);
      try {
        const nextStatus: CommentThreadStatus =
          thread.status === 'open' ? 'resolved' : 'open';
        await comments.setThreadStatus(thread.id, nextStatus);
      } finally {
        setBusyThreadId(null);
      }
    },
    [busyThreadId, comments],
  );

  const handleDeleteThread = useCallback(
    async (threadId: string) => {
      if (busyThreadId) return;
      setBusyThreadId(threadId);
      try {
        const deleted = await comments.deleteThread(threadId);
        if (deleted) {
          setConfirmDeleteThreadId(null);
        }
      } finally {
        setBusyThreadId(null);
      }
    },
    [busyThreadId, comments],
  );

  const handleComposerKeyDown = (
    event: React.KeyboardEvent<HTMLTextAreaElement>,
    onSubmit: () => void,
    onCancel: () => void,
  ) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
      event.preventDefault();
      event.stopPropagation();
      onSubmit();
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  };

  return (
    <div className="comments-panel">
      {/* Header */}
      <div className="comments-panel-header">
        <div className="comments-panel-title-group">
          <MessageSquareText size={14} className="comments-panel-title-icon" aria-hidden="true" />
          <span className="comments-panel-title">{t('sidebar:comments.title')}</span>
          {comments.openCount > 0 && (
            <span
              className="comments-open-badge"
              title={t('sidebar:comments.openCountTooltip', { count: comments.openCount })}
            >
              {comments.openCount}
            </span>
          )}
        </div>
        <div className="comments-panel-actions">
          <button
            type="button"
            className="btn-comments-header-action"
            onClick={onRequestAddComment}
            disabled={!projectRoot || !hasActiveSourceEditor}
            title={
              hasActiveSourceEditor
                ? t('sidebar:comments.addAtCursorTooltip')
                : t('sidebar:comments.selectSourceFileToComment')
            }
            aria-label={t('sidebar:comments.addAtCursorTooltip')}
          >
            <Plus size={14} />
          </button>
          <button
            type="button"
            className="btn-comments-header-action"
            onClick={() => {
              void comments.refreshComments();
            }}
            disabled={!projectRoot || comments.isLoading}
            title={t('sidebar:comments.refreshTooltip')}
            aria-label={t('sidebar:comments.refreshTooltip')}
          >
            <RefreshCw size={13} className={comments.isLoading ? 'spin' : undefined} />
          </button>
          {onClose && (
            <button
              type="button"
              className="btn-comments-header-action"
              onClick={onClose}
              title={t('sidebar:comments.closePanel')}
              aria-label={t('sidebar:comments.closePanel')}
            >
              <X size={14} />
            </button>
          )}
        </div>
      </div>

      {/* Filter Bar */}
      {projectRoot && (
        <div className="comments-filter-bar">
          <div className="comments-filter-group" role="group" aria-label={t('sidebar:comments.filters.scopeAria')}>
            <button
              type="button"
              className={`comments-filter-btn ${scope === 'file' ? 'is-active' : ''}`}
              onClick={() => setScope('file')}
              disabled={!activeRelativeFilePath}
            >
              {t('sidebar:comments.filters.currentFile')}
            </button>
            <button
              type="button"
              className={`comments-filter-btn ${scope === 'all' ? 'is-active' : ''}`}
              onClick={() => setScope('all')}
            >
              {t('sidebar:comments.filters.allFiles')}
            </button>
          </div>
          <div className="comments-filter-group" role="group" aria-label={t('sidebar:comments.filters.statusAria')}>
            <button
              type="button"
              className={`comments-filter-btn ${statusFilter === 'open' ? 'is-active' : ''}`}
              onClick={() => setStatusFilter('open')}
            >
              {t('sidebar:comments.filters.open')}
            </button>
            <button
              type="button"
              className={`comments-filter-btn ${statusFilter === 'resolved' ? 'is-active' : ''}`}
              onClick={() => setStatusFilter('resolved')}
            >
              {t('sidebar:comments.filters.resolved')}
            </button>
            <button
              type="button"
              className={`comments-filter-btn ${statusFilter === 'all' ? 'is-active' : ''}`}
              onClick={() => setStatusFilter('all')}
            >
              {t('sidebar:comments.filters.all')}
            </button>
          </div>
        </div>
      )}

      {/* Scrollable Body */}
      <div className="comments-panel-body">
        {/* Draft Composer */}
        {comments.draftTarget && (
          <div className="comment-draft-card">
            <div className="comment-draft-header">
              <span className="comment-location-badge">
                {comments.draftTarget.filePath}:
                {formatLineRange(comments.draftTarget.startLine, comments.draftTarget.endLine)}
              </span>
              <span className="comment-author-preview">
                {comments.effectiveAuthor}
              </span>
            </div>
            {comments.draftTarget.quote.trim() && (
              <blockquote className="comment-thread-quote">
                {comments.draftTarget.quote.trim()}
              </blockquote>
            )}
            <textarea
              ref={draftTextareaRef}
              className="comments-composer-input"
              rows={3}
              value={draftBody}
              placeholder={t('sidebar:comments.composer.newPlaceholder')}
              aria-label={t('sidebar:comments.composer.newAria')}
              onChange={(event) => setDraftBody(event.target.value)}
              onKeyDown={(event) =>
                handleComposerKeyDown(
                  event,
                  () => {
                    void handleSubmitDraft();
                  },
                  comments.cancelDraft,
                )
              }
            />
            <div className="comment-composer-footer">
              <span className="comment-composer-hint">
                {t('sidebar:comments.composer.submitHint')}
              </span>
              <div className="comment-composer-buttons">
                <button
                  type="button"
                  className="comments-btn-secondary"
                  onClick={comments.cancelDraft}
                  disabled={isSubmittingDraft}
                >
                  {t('common:actions.cancel')}
                </button>
                <button
                  type="button"
                  className="comments-btn-primary"
                  onClick={() => {
                    void handleSubmitDraft();
                  }}
                  disabled={!draftBody.trim() || isSubmittingDraft}
                >
                  {isSubmittingDraft
                    ? t('sidebar:comments.composer.posting')
                    : t('sidebar:comments.composer.post')}
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Empty States */}
        {!projectRoot ? (
          <div className="comments-empty-state">
            <MessageSquareText size={26} className="comments-empty-icon" aria-hidden="true" />
            <p className="comments-empty-title">{t('sidebar:comments.empty.noProject')}</p>
          </div>
        ) : comments.threads.length === 0 && !comments.draftTarget ? (
          <div className="comments-empty-state">
            <MessageSquareText size={26} className="comments-empty-icon" aria-hidden="true" />
            <p className="comments-empty-title">{t('sidebar:comments.empty.noThreads')}</p>
            <span className="comments-empty-hint">{t('sidebar:comments.empty.noThreadsHint')}</span>
          </div>
        ) : filteredThreads.length === 0 && !comments.draftTarget ? (
          <div className="comments-empty-state">
            <MessageSquareText size={24} className="comments-empty-icon" aria-hidden="true" />
            <p className="comments-empty-title">{t('sidebar:comments.empty.filteredEmpty')}</p>
            <button
              type="button"
              className="comments-btn-secondary"
              onClick={() => {
                setScope('all');
                setStatusFilter('all');
              }}
            >
              {t('sidebar:comments.empty.resetFilters')}
            </button>
          </div>
        ) : (
          <div className="comments-thread-list" role="list">
            {filteredThreads.map((thread) => {
              const isActive = thread.id === comments.activeThreadId;
              const isResolved = thread.status === 'resolved';
              const hasAgent = thread.messages.some((msg) => msg.authorKind === 'agent');
              const isDetached = thread.anchor.detached;
              const isConfirmingDelete = confirmDeleteThreadId === thread.id;
              const isBusy = busyThreadId === thread.id;
              const isReplying = replyingThreadId === thread.id;

              return (
                <article
                  key={thread.id}
                  ref={(el) => {
                    if (el) {
                      threadRefs.current.set(thread.id, el);
                    } else {
                      threadRefs.current.delete(thread.id);
                    }
                  }}
                  role="listitem"
                  className={`comment-thread-card${isActive ? ' is-active' : ''}${isResolved ? ' is-resolved' : ''}${isDetached ? ' is-detached' : ''}`}
                >
                  {/* Clickable Header */}
                  <button
                    type="button"
                    className="comment-thread-header"
                    onClick={() => {
                      comments.setActiveThreadId(thread.id);
                      onJumpToThread(thread);
                    }}
                    title={t('sidebar:comments.thread.jumpTooltip', {
                      file: thread.filePath,
                      line: thread.anchor.startLine,
                    })}
                  >
                    <div className="comment-thread-location">
                      <span className="comment-thread-file truncate">{thread.filePath}</span>
                      <span className="comment-location-badge">
                        {formatLineRange(thread.anchor.startLine, thread.anchor.endLine)}
                      </span>
                    </div>
                    <div className="comment-thread-badges">
                      {hasAgent && (
                        <span className="comment-badge comment-badge-agent" title={t('sidebar:comments.badges.agentTooltip')}>
                          <Bot size={10} aria-hidden="true" />
                          <span>{t('sidebar:comments.badges.agent')}</span>
                        </span>
                      )}
                      {isDetached && (
                        <span className="comment-badge comment-badge-detached" title={t('sidebar:comments.badges.detachedTooltip')}>
                          <AlertTriangle size={10} aria-hidden="true" />
                          <span>{t('sidebar:comments.badges.detached')}</span>
                        </span>
                      )}
                      <span className={`comment-badge ${isResolved ? 'comment-badge-resolved' : 'comment-badge-open'}`}>
                        {isResolved
                          ? t('sidebar:comments.status.resolved')
                          : t('sidebar:comments.status.open')}
                      </span>
                    </div>
                  </button>

                  {/* Quoted Excerpt */}
                  {thread.anchor.quote.trim() && (
                    <blockquote className="comment-thread-quote">
                      {thread.anchor.quote.trim()}
                    </blockquote>
                  )}

                  {/* Messages */}
                  <div className="comment-messages-list">
                    {thread.messages.map((message) => {
                      const isEditingThis =
                        editingMessage?.threadId === thread.id &&
                        editingMessage.messageId === message.id;

                      return (
                        <div key={message.id} className="comment-message-item">
                          <div className="comment-message-meta">
                            <div className="comment-message-author-row">
                              <span className="comment-message-author">{message.author}</span>
                              {message.authorKind === 'agent' && (
                                <span className="comment-badge comment-badge-agent">
                                  <Bot size={10} aria-hidden="true" />
                                  <span>{t('sidebar:comments.badges.agent')}</span>
                                </span>
                              )}
                              <span className="comment-message-time">
                                {formatCommentTimestamp(message.createdAt, intlLocale)}
                                {message.updatedAt ? ` · ${t('sidebar:comments.message.edited')}` : ''}
                              </span>
                            </div>
                            {!isEditingThis && (
                              <div className="comment-message-actions">
                                <button
                                  type="button"
                                  className="btn-comment-icon"
                                  title={t('sidebar:comments.message.editTooltip')}
                                  aria-label={t('sidebar:comments.message.editTooltip')}
                                  onClick={() => {
                                    setEditingMessage({ threadId: thread.id, messageId: message.id });
                                    setEditBody(message.body);
                                  }}
                                >
                                  <Pencil size={12} />
                                </button>
                                <button
                                  type="button"
                                  className="btn-comment-icon btn-comment-icon-danger"
                                  title={t('sidebar:comments.message.deleteTooltip')}
                                  aria-label={t('sidebar:comments.message.deleteTooltip')}
                                  onClick={() => {
                                    void comments.deleteMessage(thread.id, message.id);
                                  }}
                                >
                                  <Trash2 size={12} />
                                </button>
                              </div>
                            )}
                          </div>

                          {isEditingThis ? (
                            <div className="comment-inline-editor">
                              <textarea
                                className="comments-composer-input"
                                rows={2}
                                value={editBody}
                                aria-label={t('sidebar:comments.message.editAria')}
                                autoFocus
                                onChange={(event) => setEditBody(event.target.value)}
                                onKeyDown={(event) =>
                                  handleComposerKeyDown(
                                    event,
                                    () => {
                                      void handleSubmitEdit();
                                    },
                                    () => {
                                      setEditingMessage(null);
                                      setEditBody('');
                                    },
                                  )
                                }
                              />
                              <div className="comment-composer-buttons">
                                <button
                                  type="button"
                                  className="comments-btn-secondary"
                                  disabled={isSubmittingEdit}
                                  onClick={() => {
                                    setEditingMessage(null);
                                    setEditBody('');
                                  }}
                                >
                                  {t('common:actions.cancel')}
                                </button>
                                <button
                                  type="button"
                                  className="comments-btn-primary"
                                  disabled={!editBody.trim() || isSubmittingEdit}
                                  onClick={() => {
                                    void handleSubmitEdit();
                                  }}
                                >
                                  {t('common:actions.save')}
                                </button>
                              </div>
                            </div>
                          ) : (
                            <p className="comment-message-body">{message.body}</p>
                          )}
                        </div>
                      );
                    })}
                  </div>

                  {/* Reply Composer */}
                  {isReplying && (
                    <div className="comment-reply-composer">
                      <textarea
                        className="comments-composer-input"
                        rows={2}
                        value={replyBody}
                        placeholder={t('sidebar:comments.composer.replyPlaceholder')}
                        aria-label={t('sidebar:comments.composer.replyAria')}
                        autoFocus
                        onChange={(event) => setReplyBody(event.target.value)}
                        onKeyDown={(event) =>
                          handleComposerKeyDown(
                            event,
                            () => {
                              void handleSubmitReply(thread.id);
                            },
                            () => {
                              setReplyingThreadId(null);
                              setReplyBody('');
                            },
                          )
                        }
                      />
                      <div className="comment-composer-buttons">
                        <button
                          type="button"
                          className="comments-btn-secondary"
                          disabled={isSubmittingReply}
                          onClick={() => {
                            setReplyingThreadId(null);
                            setReplyBody('');
                          }}
                        >
                          {t('common:actions.cancel')}
                        </button>
                        <button
                          type="button"
                          className="comments-btn-primary"
                          disabled={!replyBody.trim() || isSubmittingReply}
                          onClick={() => {
                            void handleSubmitReply(thread.id);
                          }}
                        >
                          {isSubmittingReply
                            ? t('sidebar:comments.composer.replying')
                            : t('sidebar:comments.composer.reply')}
                        </button>
                      </div>
                    </div>
                  )}

                  {/* Thread Footer Actions */}
                  <div className="comment-thread-footer">
                    {isConfirmingDelete ? (
                      <div className="comment-delete-confirm">
                        <span className="comment-delete-confirm-label">
                          {t('sidebar:comments.thread.confirmDeletePrompt')}
                        </span>
                        <div className="comment-composer-buttons">
                          <button
                            type="button"
                            className="comments-btn-secondary"
                            disabled={isBusy}
                            onClick={() => setConfirmDeleteThreadId(null)}
                          >
                            {t('common:actions.cancel')}
                          </button>
                          <button
                            type="button"
                            className="comments-btn-danger"
                            disabled={isBusy}
                            onClick={() => {
                              void handleDeleteThread(thread.id);
                            }}
                          >
                            {t('common:actions.delete')}
                          </button>
                        </div>
                      </div>
                    ) : (
                      <>
                        <div className="comment-thread-footer-left">
                          <button
                            type="button"
                            className="comments-action-link"
                            onClick={() => {
                              setReplyingThreadId((prev) => (prev === thread.id ? null : thread.id));
                              setReplyBody('');
                            }}
                          >
                            <Reply size={12} aria-hidden="true" />
                            <span>{t('sidebar:comments.thread.replyAction')}</span>
                          </button>
                          <button
                            type="button"
                            className="comments-action-link"
                            onClick={() => {
                              comments.setActiveThreadId(thread.id);
                              onJumpToThread(thread);
                            }}
                          >
                            <CornerDownRight size={12} aria-hidden="true" />
                            <span>{t('sidebar:comments.thread.jumpAction')}</span>
                          </button>
                        </div>
                        <div className="comment-thread-footer-right">
                          <button
                            type="button"
                            className="comments-action-link"
                            disabled={isBusy}
                            onClick={() => {
                              void handleToggleStatus(thread);
                            }}
                          >
                            {isResolved ? (
                              <>
                                <RotateCcw size={12} aria-hidden="true" />
                                <span>{t('sidebar:comments.thread.reopenAction')}</span>
                              </>
                            ) : (
                              <>
                                <CheckCircle2 size={12} aria-hidden="true" />
                                <span>{t('sidebar:comments.thread.resolveAction')}</span>
                              </>
                            )}
                          </button>
                          <button
                            type="button"
                            className="btn-comment-icon btn-comment-icon-danger"
                            disabled={isBusy}
                            title={t('sidebar:comments.thread.deleteTooltip')}
                            aria-label={t('sidebar:comments.thread.deleteTooltip')}
                            onClick={() => setConfirmDeleteThreadId(thread.id)}
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      </>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
