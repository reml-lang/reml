export type GitGraphOptions = {
  maxCount?: number;
  all?: boolean;
  branch?: string | null;
  includeRemotes?: boolean;
  includeTags?: boolean;
};

export type GitGraphRefKind = "head" | "remote" | "tag" | "stash" | "other";

export type GitGraphRef = {
  name: string;
  fullName: string;
  kind: GitGraphRefKind;
  current?: boolean;
};

export type GitGraphCommit = {
  hash: string;
  shortHash: string;
  parents: string[];
  authorName: string;
  authorEmail: string;
  authorDate: string;
  subject: string;
  refs: GitGraphRef[];
  isHead: boolean;
};

export type GitGraphResult = {
  rootPath: string;
  head?: string | null;
  currentBranch?: string | null;
  commits: GitGraphCommit[];
  truncated: boolean;
  maxCount: number;
};

export type GitCommitFileChangeStatus =
  | "added"
  | "modified"
  | "deleted"
  | "renamed"
  | "copied"
  | "typechange"
  | "unknown";

export type GitCommitFileChange = {
  path: string;
  originalPath?: string | null;
  status: GitCommitFileChangeStatus;
};

export type GitCommitFilesResult = {
  commitHash: string;
  files: GitCommitFileChange[];
};

export type GitCommitFileDiffResult = {
  commitHash: string;
  path: string;
  diff: string;
};
