export type CommentThreadStatus = 'open' | 'resolved';

export type CommentAuthorKind = 'user' | 'agent';

export interface CommentAnchor {
  startLine: number;
  endLine: number;
  startColumn?: number;
  endColumn?: number;
  quote: string;
  contextBefore: string;
  contextAfter: string;
  detached: boolean;
}

export interface CommentMessage {
  id: string;
  author: string;
  authorKind: CommentAuthorKind;
  body: string;
  createdAt: string;
  updatedAt?: string;
}

export interface CommentThread {
  id: string;
  filePath: string;
  anchor: CommentAnchor;
  status: CommentThreadStatus;
  createdAt: string;
  updatedAt: string;
  messages: CommentMessage[];
}

export interface CommentsStore {
  schemaVersion: number;
  threads: CommentThread[];
}

export interface CommentDraftTarget {
  filePath: string;
  startLine: number;
  endLine: number;
  startColumn?: number;
  endColumn?: number;
  quote: string;
}
