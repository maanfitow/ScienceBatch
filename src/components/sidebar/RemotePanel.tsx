import React, { FormEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ask } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import {
  AlertCircle,
  Download,
  ExternalLink,
  FolderGit2,
  GitBranch,
  Link2,
  LoaderCircle,
  Lock,
  Pencil,
  Plus,
  RotateCw,
  Search,
  X,
} from 'lucide-react';
import type {
  GitAccountStatus,
  GitProvider,
  GitProviderRepo,
  GitRepositoryInfo,
  GitStatusResult,
} from '../../types/git';
import { useGitOperation } from '../../hooks/useGitOperation';
import { translateBackendError } from '../../i18n/backendMessages';
import { GitAccountSection, GIT_ACCOUNTS_CHANGED_EVENT } from './GitAccountSection';
import { GitProviderIcon, providerForRemoteUrl } from './GitProviderIcon';
import './gitWorkflows.css';

interface RemotePanelProps {
  projectRoot: string | null;
  projectName?: string;
  onOpenCloneRepository?: () => void;
  onClose?: () => void;
}

const sanitizeRepoSlug = (raw: string): string =>
  raw
    .trim()
    .replace(/[^a-zA-Z0-9._-]+/g, '-')
    .replace(/^-+|-+$/g, '');

const redactRemoteLabel = (url: string): string => {
  try {
    const parsed = new URL(url);
    if (!parsed.username && !parsed.password) return url;
    parsed.username = parsed.username ? '***' : '';
    parsed.password = '';
    return parsed.toString();
  } catch {
    return url.replace(/(https?:\/\/)[^/@\s]+@/gi, '$1***@');
  }
};

const toProviderWebUrl = (rawUrl: string): string | null => {
  const trimmed = rawUrl.trim();
  if (!trimmed) return null;
  const sshMatch = /^git@(github\.com|gitlab\.com):(.+?)(?:\.git)?\/?$/i.exec(trimmed);
  if (sshMatch) {
    return `https://${sshMatch[1].toLowerCase()}/${sshMatch[2]}`;
  }
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase();
    if (host !== 'github.com' && host !== 'gitlab.com') return null;
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return null;
    const cleanPath = parsed.pathname.replace(/\.git\/?$/i, '').replace(/\/+$/, '');
    return cleanPath ? `https://${host}${cleanPath}` : `https://${host}`;
  } catch {
    return null;
  }
};

export const RemotePanel: React.FC<RemotePanelProps> = ({
  projectRoot,
  projectName,
  onOpenCloneRepository,
  onClose,
}) => {
  const { t } = useTranslation(['git', 'common']);
  const { running, progress, error: operationError, run, clearError } = useGitOperation(projectRoot);

  const [accounts, setAccounts] = useState<GitAccountStatus[]>([]);
  const [status, setStatus] = useState<GitStatusResult | null>(null);
  const [info, setInfo] = useState<GitRepositoryInfo | null>(null);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [working, setWorking] = useState(false);
  const [panelError, setPanelError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Manual add/edit remote state
  const [remoteFormMode, setRemoteFormMode] = useState<'add' | 'edit' | null>(null);
  const [remoteName, setRemoteName] = useState('origin');
  const [remoteUrl, setRemoteUrl] = useState('');

  // Create provider repo state
  const [createRepoOpen, setCreateRepoOpen] = useState(false);
  const [createProvider, setCreateProvider] = useState<GitProvider>('github');
  const [createName, setCreateName] = useState('');
  const [createPrivate, setCreatePrivate] = useState(true);
  const [creatingRepo, setCreatingRepo] = useState(false);

  // Link existing provider repo state
  const [browseProvider, setBrowseProvider] = useState<GitProvider | null>(null);
  const [providerRepos, setProviderRepos] = useState<Partial<Record<GitProvider, GitProviderRepo[]>>>({});
  const [loadingReposProvider, setLoadingReposProvider] = useState<GitProvider | null>(null);
  const [repoFilter, setRepoFilter] = useState('');

  const mountedRef = useRef(true);
  const rootRef = useRef(projectRoot);
  const requestIdRef = useRef(0);
  const repoRequestIdRef = useRef(0);
  rootRef.current = projectRoot;

  const signedInAccounts = useMemo(
    () => accounts.filter(account => account.signedIn),
    [accounts],
  );

  const refresh = useCallback(async (quiet = false) => {
    const targetRoot = projectRoot;
    const reqId = ++requestIdRef.current;
    if (!targetRoot) {
      setStatus(null);
      setInfo(null);
      setLoading(false);
      setRefreshing(false);
      return;
    }
    if (quiet) setRefreshing(true);
    else setLoading(true);
    setPanelError(null);
    try {
      const nextStatus = await invoke<GitStatusResult>('get_git_status', { projectPath: targetRoot });
      if (!mountedRef.current || rootRef.current !== targetRoot || reqId !== requestIdRef.current) return;
      setStatus(nextStatus);
      if (nextStatus.gitAvailable && nextStatus.isGitRepo) {
        const nextInfo = await invoke<GitRepositoryInfo>('get_git_repository_info', { projectPath: targetRoot });
        if (!mountedRef.current || rootRef.current !== targetRoot || reqId !== requestIdRef.current) return;
        setInfo(nextInfo);
      } else {
        setInfo(null);
      }
    } catch (reason) {
      if (mountedRef.current && rootRef.current === targetRoot && reqId === requestIdRef.current) {
        setPanelError(translateBackendError(reason));
      }
    } finally {
      if (mountedRef.current && rootRef.current === targetRoot && reqId === requestIdRef.current) {
        setLoading(false);
        setRefreshing(false);
      }
    }
  }, [projectRoot]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      requestIdRef.current++;
      repoRequestIdRef.current++;
    };
  }, []);

  useEffect(() => {
    setRemoteFormMode(null);
    setCreateRepoOpen(false);
    setBrowseProvider(null);
    setPanelError(null);
    setNotice(null);
    void refresh(false);
  }, [projectRoot, refresh]);

  useEffect(() => {
    const handleGitChanged = () => {
      void refresh(true);
    };
    const handleAccountsChanged = () => {
      setProviderRepos({});
    };
    window.addEventListener('sciencebatch:git-status-changed', handleGitChanged);
    window.addEventListener(GIT_ACCOUNTS_CHANGED_EVENT, handleAccountsChanged);
    return () => {
      window.removeEventListener('sciencebatch:git-status-changed', handleGitChanged);
      window.removeEventListener(GIT_ACCOUNTS_CHANGED_EVENT, handleAccountsChanged);
    };
  }, [refresh]);

  const handleAccountsChange = useCallback((nextAccounts: GitAccountStatus[]) => {
    setAccounts(nextAccounts);
    const active = nextAccounts.filter(account => account.signedIn);
    if (!active.length) {
      setCreateRepoOpen(false);
      setBrowseProvider(null);
    } else {
      if (!active.some(account => account.provider === createProvider)) {
        setCreateProvider(active[0].provider);
      }
      if (browseProvider && !active.some(account => account.provider === browseProvider)) {
        setBrowseProvider(null);
      }
    }
  }, [browseProvider, createProvider]);

  const providerLabel = (provider: GitProvider) =>
    provider === 'github' ? t('git:providers.github') : t('git:providers.gitlab');

  const openExternal = async (url: string) => {
    try {
      await invoke('open_external_url', { url });
    } catch (reason) {
      if (mountedRef.current) {
        setPanelError(translateBackendError(reason));
      }
    }
  };

  const handleInitializeGit = async () => {
    if (!projectRoot || working || running) return;
    const targetRoot = projectRoot;
    const confirmed = await ask(
      t('git:status.initializeConfirmMessage', { path: targetRoot }),
      {
        title: t('git:status.initializeConfirmTitle'),
        kind: 'info',
        okLabel: t('git:status.initializeConfirmOk'),
        cancelLabel: t('common:actions.cancel'),
      },
    );
    if (!confirmed || !mountedRef.current || rootRef.current !== targetRoot) return;
    setWorking(true);
    setPanelError(null);
    try {
      const next = await invoke<GitStatusResult>('initialize_git_repository', { projectPath: targetRoot });
      if (!mountedRef.current || rootRef.current !== targetRoot) return;
      setStatus(next);
      window.dispatchEvent(new Event('sciencebatch:git-status-changed'));
      await refresh(true);
    } catch (reason) {
      if (mountedRef.current && rootRef.current === targetRoot) {
        setPanelError(translateBackendError(reason));
      }
    } finally {
      if (mountedRef.current) setWorking(false);
    }
  };

  const applyRemoteUrl = async (name: string, url: string, successNotice?: string) => {
    if (!projectRoot || running || working) return;
    const targetRoot = projectRoot;
    clearError();
    setPanelError(null);
    setNotice(null);
    try {
      await run('remote', 'set_git_remote', {
        projectPath: targetRoot,
        name: name.trim(),
        url: url.trim(),
      });
      if (!mountedRef.current || rootRef.current !== targetRoot) return;
      setRemoteFormMode(null);
      setBrowseProvider(null);
      if (successNotice) setNotice(successNotice);
      window.dispatchEvent(new Event('sciencebatch:git-status-changed'));
      await refresh(true);
    } catch {
      /* Structured error is captured by useGitOperation. */
    }
  };

  const beginAddRemote = () => {
    setCreateRepoOpen(false);
    setBrowseProvider(null);
    clearError();
    setPanelError(null);
    setNotice(null);
    const hasOrigin = Boolean(info?.remotes.some(remote => remote.name === 'origin'));
    setRemoteName(hasOrigin ? '' : 'origin');
    setRemoteUrl('');
    setRemoteFormMode('add');
  };

  const beginEditRemote = (name: string, currentUrl: string) => {
    setCreateRepoOpen(false);
    setBrowseProvider(null);
    clearError();
    setPanelError(null);
    setNotice(null);
    setRemoteName(name);
    setRemoteUrl(currentUrl);
    setRemoteFormMode('edit');
  };

  const submitManualRemote = async (event: FormEvent) => {
    event.preventDefault();
    const trimmedName = remoteName.trim();
    const trimmedUrl = remoteUrl.trim();
    if (!trimmedName || !trimmedUrl) return;
    if (remoteFormMode === 'add' && info?.remotes.some(remote => remote.name === trimmedName)) {
      setPanelError(t('git:workflow.dialog.duplicateRemoteError'));
      return;
    }
    await applyRemoteUrl(trimmedName, trimmedUrl, t('git:remote.remoteSavedNotice', { name: trimmedName }));
  };

  const beginCreateRepo = (provider: GitProvider) => {
    setRemoteFormMode(null);
    setBrowseProvider(null);
    clearError();
    setPanelError(null);
    setNotice(null);
    const fallbackSlug = sanitizeRepoSlug(
      projectName || (projectRoot ? projectRoot.split(/[/\\]/).filter(Boolean).pop() || '' : ''),
    );
    setCreateProvider(provider);
    setCreateName(current => (current.trim() ? current : fallbackSlug));
    setCreateRepoOpen(true);
  };

  const submitCreateRepo = async (event: FormEvent) => {
    event.preventDefault();
    const trimmedName = createName.trim();
    if (!trimmedName || !projectRoot || creatingRepo || running || working) return;
    const targetRoot = projectRoot;
    setCreatingRepo(true);
    setPanelError(null);
    setNotice(null);
    clearError();
    try {
      const created = await invoke<GitProviderRepo>('create_git_provider_repository', {
        provider: createProvider,
        name: trimmedName,
        private: createPrivate,
        description: null,
      });
      if (!mountedRef.current || rootRef.current !== targetRoot) return;
      setCreateRepoOpen(false);
      setCreateName('');
      const hasOrigin = Boolean(info?.remotes.some(remote => remote.name === 'origin'));
      const targetRemoteName = hasOrigin ? createProvider : 'origin';
      if (hasOrigin && info?.remotes.some(remote => remote.name === targetRemoteName)) {
        setRemoteFormMode('add');
        setRemoteName('');
        setRemoteUrl(created.cloneUrl);
        setNotice(t('git:workflow.dialog.createdOriginExistsNotice', { name: created.fullName }));
      } else {
        await applyRemoteUrl(
          targetRemoteName,
          created.cloneUrl,
          t('git:workflow.dialog.createdLinkedNotice', { name: created.fullName }),
        );
      }
    } catch (reason) {
      if (mountedRef.current && rootRef.current === targetRoot) {
        setPanelError(translateBackendError(reason));
      }
    } finally {
      if (mountedRef.current && rootRef.current === targetRoot) {
        setCreatingRepo(false);
      }
    }
  };

  const openExistingRepoPicker = async (provider: GitProvider, forceRefresh = false) => {
    if (browseProvider === provider && !forceRefresh) {
      setBrowseProvider(null);
      return;
    }
    setCreateRepoOpen(false);
    setRemoteFormMode(null);
    setBrowseProvider(provider);
    setRepoFilter('');
    setPanelError(null);

    if (!forceRefresh && providerRepos[provider]) return;

    const reqId = ++repoRequestIdRef.current;
    setLoadingReposProvider(provider);
    try {
      const repos = await invoke<GitProviderRepo[]>('list_git_provider_repositories', { provider });
      if (!mountedRef.current || reqId !== repoRequestIdRef.current) return;
      setProviderRepos(current => ({ ...current, [provider]: repos }));
    } catch (reason) {
      if (mountedRef.current && reqId === repoRequestIdRef.current) {
        setPanelError(
          translateBackendError(
            reason,
            null,
            t('git:clone.errors.loadProviderReposFailed', { provider: providerLabel(provider) }),
          ),
        );
      }
    } finally {
      if (mountedRef.current && reqId === repoRequestIdRef.current) {
        setLoadingReposProvider(null);
      }
    }
  };

  const filteredRepos = useMemo(() => {
    if (!browseProvider) return [];
    const list = providerRepos[browseProvider] ?? [];
    const needle = repoFilter.trim().toLowerCase();
    if (!needle) return list;
    return list.filter(
      repo =>
        repo.fullName.toLowerCase().includes(needle) ||
        repo.name.toLowerCase().includes(needle),
    );
  }, [browseProvider, providerRepos, repoFilter]);

  const busy = loading || working || running || creatingRepo;
  const remotes = info?.remotes ?? [];

  return (
    <div className="remote-panel-container">
      <div className="git-status-view-header">
        <div className="git-header-left">
          <span className="git-view-title">{t('git:remote.title')}</span>
        </div>
        <div className="git-view-header-actions">
          {projectRoot && (
            <button
              type="button"
              className={`btn-git-header-action ${refreshing ? 'animate-spin' : ''}`}
              onClick={() => void refresh(true)}
              title={t('git:status.refreshTitle')}
              disabled={refreshing || busy}
            >
              <RotateCw size={13} />
            </button>
          )}
          {onClose && (
            <button
              type="button"
              className="btn-git-header-action"
              onClick={onClose}
              title={t('git:status.closeTitle')}
            >
              <X size={14} />
            </button>
          )}
        </div>
      </div>

      <div className="remote-panel-body">
        <GitAccountSection disabled={working || running || creatingRepo} onAccountsChange={handleAccountsChange} />

        <section className="remote-repo-section" aria-label={t('git:remote.repositorySectionAria')}>
          <div className="remote-repo-header">
            <h3>{t('git:remote.repositorySectionTitle')}</h3>
            {onOpenCloneRepository && (
              <button
                type="button"
                className="git-workflow-quiet"
                onClick={onOpenCloneRepository}
                disabled={busy}
              >
                <FolderGit2 size={12} />
                <span>{t('git:remote.cloneAction')}</span>
              </button>
            )}
          </div>

          {!projectRoot ? (
            <p className="git-workflow-muted">{t('git:remote.noProjectDesc')}</p>
          ) : loading && !status ? (
            <div className="git-account-waiting" role="status">
              <LoaderCircle size={13} className="animate-spin" />
              <span>{t('git:status.checkingStatus')}</span>
            </div>
          ) : status && !status.gitAvailable ? (
            <div className="remote-repo-empty">
              <p className="git-workflow-muted">{t('git:status.gitNotInstalledDesc')}</p>
              <button
                type="button"
                className="git-workflow-secondary"
                onClick={() => void openExternal('https://git-scm.com/downloads')}
              >
                <Download size={12} />
                <span>{t('git:status.getGit')}</span>
              </button>
            </div>
          ) : status && !status.isGitRepo ? (
            <div className="remote-repo-empty">
              <p className="git-workflow-muted">{t('git:remote.notRepoDesc')}</p>
              <button
                type="button"
                className="git-workflow-primary"
                onClick={() => void handleInitializeGit()}
                disabled={busy}
              >
                <GitBranch size={12} />
                <span>{t('git:status.initializeGit')}</span>
              </button>
            </div>
          ) : status?.error ? (
            <div className="git-workflow-error" role="alert">
              <AlertCircle size={13} /> {translateBackendError(status.error)}
            </div>
          ) : (
            <div className="remote-repo-content">
              {remotes.length > 0 ? (
                <div className="remote-list">
                  {remotes.map(remote => {
                    const webUrl = toProviderWebUrl(remote.fetchUrl) ?? toProviderWebUrl(remote.pushUrl);
                    const safeUrl = redactRemoteLabel(remote.fetchUrl);
                    return (
                      <div key={remote.name} className="remote-card">
                        <div className="remote-card-top">
                          <span className="remote-card-name">
                            <GitProviderIcon provider={providerForRemoteUrl(remote.fetchUrl)} />
                            <strong>{remote.name}</strong>
                          </span>
                          <div className="remote-card-actions">
                            {webUrl && (
                              <button
                                type="button"
                                className="git-workflow-quiet"
                                onClick={() => void openExternal(webUrl)}
                                title={t('git:remote.openInBrowser')}
                                aria-label={t('git:remote.openInBrowser')}
                              >
                                <ExternalLink size={12} />
                              </button>
                            )}
                            <button
                              type="button"
                              className="git-workflow-quiet"
                              onClick={() => beginEditRemote(remote.name, remote.fetchUrl)}
                              disabled={busy}
                              title={t('git:workflow.dialog.editFetchUrl')}
                              aria-label={t('git:workflow.dialog.editFetchUrl')}
                            >
                              <Pencil size={12} />
                            </button>
                          </div>
                        </div>
                        <div className="remote-card-url" title={safeUrl}>
                          {safeUrl}
                        </div>
                      </div>
                    );
                  })}

                  {info?.upstream && (
                    <p className="git-workflow-muted">
                      {t('git:remote.trackingBranch', { upstream: info.upstream })}
                    </p>
                  )}

                  <div className="remote-quick-actions">
                    <button
                      type="button"
                      className="git-workflow-secondary"
                      onClick={beginAddRemote}
                      disabled={busy}
                    >
                      <Plus size={12} />
                      <span>{t('git:remote.addRemoteAction')}</span>
                    </button>
                  </div>
                </div>
              ) : (
                <div className="remote-connect-card">
                  <p className="git-workflow-muted">{t('git:remote.noRemotesDesc')}</p>

                  {signedInAccounts.length > 0 ? (
                    <div className="remote-provider-actions">
                      {signedInAccounts.map(account => {
                        const label = providerLabel(account.provider);
                        const isBrowsing = browseProvider === account.provider;
                        return (
                          <div key={account.provider} className="remote-provider-group">
                            <div className="remote-provider-group-label">
                              <GitProviderIcon provider={account.provider} />
                              <span>
                                {label}
                                {account.username ? ` (@${account.username})` : ''}
                              </span>
                            </div>
                            <div className="remote-provider-group-buttons">
                              <button
                                type="button"
                                className="git-workflow-primary"
                                onClick={() => beginCreateRepo(account.provider)}
                                disabled={busy}
                              >
                                <Plus size={12} />
                                <span>{t('git:remote.createRepoShort')}</span>
                              </button>
                              <button
                                type="button"
                                className="git-workflow-secondary"
                                onClick={() => void openExistingRepoPicker(account.provider)}
                                disabled={busy}
                                aria-expanded={isBrowsing}
                              >
                                <Link2 size={12} />
                                <span>{t('git:remote.pickExistingShort')}</span>
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  ) : (
                    <p className="git-workflow-muted">{t('git:remote.signInHint')}</p>
                  )}

                  <button
                    type="button"
                    className="git-workflow-quiet remote-manual-trigger"
                    onClick={beginAddRemote}
                    disabled={busy}
                  >
                    <Link2 size={12} />
                    <span>{t('git:remote.linkByUrlAction')}</span>
                  </button>
                </div>
              )}

              {browseProvider && (
                <div className="remote-repo-picker">
                  <div className="remote-repo-picker-bar">
                    <div className="remote-repo-filter-wrap">
                      <Search size={12} aria-hidden="true" />
                      <input
                        type="text"
                        value={repoFilter}
                        onChange={event => setRepoFilter(event.target.value)}
                        placeholder={t('git:clone.filterPlaceholder', { provider: providerLabel(browseProvider) })}
                        aria-label={t('git:clone.filterAria')}
                        disabled={busy}
                      />
                    </div>
                    <button
                      type="button"
                      className="git-workflow-quiet"
                      onClick={() => void openExistingRepoPicker(browseProvider, true)}
                      disabled={busy || loadingReposProvider === browseProvider}
                      title={t('git:clone.refreshTitle')}
                      aria-label={t('git:clone.refreshTitle')}
                    >
                      <RotateCw size={12} className={loadingReposProvider === browseProvider ? 'animate-spin' : undefined} />
                    </button>
                  </div>

                  {loadingReposProvider === browseProvider ? (
                    <div className="git-account-waiting" role="status">
                      <LoaderCircle size={12} className="animate-spin" />
                      <span>{t('git:clone.loadingRepositories')}</span>
                    </div>
                  ) : filteredRepos.length === 0 ? (
                    <p className="git-workflow-muted">
                      {(providerRepos[browseProvider]?.length ?? 0) === 0
                        ? t('git:clone.noAccountRepos')
                        : t('git:clone.noMatchingRepos')}
                    </p>
                  ) : (
                    <div className="remote-repo-picker-list" role="listbox" aria-label={t('git:clone.availableRepositoriesAria')}>
                      {filteredRepos.map(repo => (
                        <button
                          key={repo.id}
                          type="button"
                          className="remote-repo-picker-item"
                          onClick={() =>
                            void applyRemoteUrl(
                              'origin',
                              repo.cloneUrl,
                              t('git:remote.linkedRepoNotice', { name: repo.fullName }),
                            )
                          }
                          disabled={busy}
                        >
                          <span className="remote-repo-picker-name" title={repo.fullName}>
                            {repo.fullName}
                          </span>
                          {repo.private && <Lock size={11} aria-label={t('git:clone.privateRepoTitle')} />}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {createRepoOpen && (
                <form className="git-repository-form remote-inline-form" onSubmit={event => void submitCreateRepo(event)}>
                  <h3>{t('git:workflow.dialog.createOnProvider', { provider: providerLabel(createProvider) })}</h3>
                  <label htmlFor="remote-panel-create-name">{t('git:workflow.dialog.repoNameLabel')}</label>
                  <input
                    id="remote-panel-create-name"
                    value={createName}
                    onChange={event => setCreateName(event.target.value)}
                    placeholder={t('git:workflow.dialog.repoNamePlaceholder')}
                    required
                    disabled={busy}
                    autoComplete="off"
                  />
                  <label className="git-repository-checkbox">
                    <input
                      type="checkbox"
                      checked={createPrivate}
                      onChange={event => setCreatePrivate(event.target.checked)}
                      disabled={busy}
                    />
                    <span>{t('git:workflow.dialog.privateRepo')}</span>
                  </label>
                  <div className="git-repository-form-actions">
                    <button
                      type="submit"
                      className="git-workflow-primary"
                      disabled={busy || !createName.trim()}
                    >
                      {creatingRepo ? (
                        <>
                          <LoaderCircle size={12} className="animate-spin" />
                          <span>{t('git:workflow.dialog.creating')}</span>
                        </>
                      ) : (
                        <span>{t('git:workflow.dialog.createRepoHeading')}</span>
                      )}
                    </button>
                    <button
                      type="button"
                      className="git-workflow-quiet"
                      onClick={() => setCreateRepoOpen(false)}
                      disabled={busy}
                    >
                      {t('common:actions.cancel')}
                    </button>
                  </div>
                </form>
              )}

              {remoteFormMode && (
                <form className="git-repository-form remote-inline-form" onSubmit={event => void submitManualRemote(event)}>
                  <h3>
                    {remoteFormMode === 'edit'
                      ? t('git:workflow.dialog.editRemoteHeading', { name: remoteName })
                      : t('git:workflow.dialog.linkExistingRepo')}
                  </h3>
                  {remoteFormMode === 'add' && (
                    <>
                      <label htmlFor="remote-panel-remote-name">{t('git:workflow.dialog.remoteNameLabel')}</label>
                      <input
                        id="remote-panel-remote-name"
                        value={remoteName}
                        onChange={event => setRemoteName(event.target.value)}
                        placeholder={t('git:workflow.dialog.remoteNamePlaceholder')}
                        required
                        disabled={busy}
                        autoComplete="off"
                      />
                    </>
                  )}
                  <label htmlFor="remote-panel-remote-url">
                    {remoteFormMode === 'edit'
                      ? t('git:workflow.dialog.fetchUrlLabel')
                      : t('git:workflow.dialog.repositoryUrlLabel')}
                  </label>
                  <input
                    id="remote-panel-remote-url"
                    value={remoteUrl}
                    onChange={event => setRemoteUrl(event.target.value)}
                    placeholder={t('git:workflow.dialog.remoteUrlPlaceholder')}
                    required
                    disabled={busy}
                    autoComplete="url"
                  />
                  <div className="git-repository-form-actions">
                    <button
                      type="submit"
                      className="git-workflow-primary"
                      disabled={busy || !remoteName.trim() || !remoteUrl.trim()}
                    >
                      {t('git:workflow.dialog.saveRemote')}
                    </button>
                    <button
                      type="button"
                      className="git-workflow-quiet"
                      onClick={() => setRemoteFormMode(null)}
                      disabled={busy}
                    >
                      {t('common:actions.cancel')}
                    </button>
                  </div>
                </form>
              )}

              {(running || progress) && (
                <div className="git-workflow-progress" role="status" aria-live="polite">
                  <LoaderCircle size={12} className="animate-spin" />
                  <span>{progress ? progress.message : t('git:workflow.startingOperation')}</span>
                </div>
              )}

              {notice && (
                <div className="git-workflow-progress" role="status">
                  {notice}
                </div>
              )}
            </div>
          )}

          {(panelError || operationError) && (
            <div className="git-workflow-error" role="alert">
              {panelError || operationError?.message}
            </div>
          )}
        </section>
      </div>
    </div>
  );
};
