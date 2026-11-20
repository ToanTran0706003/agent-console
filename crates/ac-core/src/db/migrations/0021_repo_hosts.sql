CREATE TABLE repo_hosts (
    repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    repo_path TEXT NOT NULL,
    PRIMARY KEY (repo_id, host_id)
);
INSERT INTO repo_hosts (repo_id, host_id, repo_path)
SELECT r.id, h.host_id, h.repo_path
FROM project_hosts AS h JOIN repos AS r ON r.project_id = h.project_id
WHERE (SELECT COUNT(*) FROM repos WHERE project_id = h.project_id) = 1;
DROP TABLE project_hosts;

-- Only worktrees created on a remote host have a remote repository. Earlier
-- sessions could carry a remote host ID even though their worktree was local.
ALTER TABLE worktrees ADD COLUMN remote_repo_path TEXT;
