"""通过 GitHub Git Data API 发布本地提交（git 传输通道不可用时的备用路径）。

适用场景：
    `git push` 报 SSL unexpected eof / CONNECT tunnel 502 / 连接超时，
    但 `gh api` 可用（api.github.com 可达）。

做法：
    逐个文件建 blob → 建 tree（base_tree 取远端 main）→ 建 commit（沿用本地
    author/committer 与提交信息）→ 更新 refs/heads/main。元数据一致时远端
    commit SHA 与本地完全相同，随后同步本地 origin/main 引用。

用法：
    python tools/publish_via_api.py            # 发布当前 HEAD
    python tools/publish_via_api.py --dry-run  # 只建对象，不更新 ref

限制：
    - 只处理新增与修改，不处理删除与重命名（需要时自行扩展 entries 的 sha=None）。
    - 所有文件按 100644 提交，不保留可执行位。
    - 令牌缺 workflow 权限时，含 .github/workflows/ 的提交会被 GitHub 拒绝（404）。
    - 依赖 gh CLI 已登录，且 git remote origin 指向 GitHub。
"""

import base64, json, os, re, subprocess, sys, tempfile, time
from datetime import datetime, timedelta, timezone

CWD = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def git(*args, binary=False):
    r = subprocess.run(["git", *args], cwd=CWD, capture_output=True)
    if r.returncode != 0:
        raise SystemExit(f"git {' '.join(args)} 失败: {r.stderr.decode('utf-8', 'replace')}")
    return r.stdout if binary else r.stdout.decode("utf-8")


def repo_slug():
    url = git("remote", "get-url", "origin").strip()
    m = re.search(r"github\.com[:/]([^/]+/[^/]+?)(?:\.git)?$", url)
    if not m:
        raise SystemExit(f"无法从 origin 解析 owner/repo: {url}")
    return m.group(1)


REPO = repo_slug()
TRANSIENT = ("TLS handshake timeout", "EOF", "502", "timeout", "connection reset")


def api(endpoint, payload=None, method="POST"):
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as f:
        json.dump(payload or {}, f, ensure_ascii=False)
        path = f.name
    try:
        cmd = ["gh", "api", endpoint, "--method", method, "--input", path]
        last = ""
        for attempt in range(5):
            r = subprocess.run(cmd, capture_output=True)
            if r.returncode == 0:
                return json.loads(r.stdout.decode("utf-8"))
            last = r.stderr.decode("utf-8", "replace")[:400]
            if any(t in last for t in TRANSIENT):
                time.sleep(2 + attempt * 2)
                continue
            raise SystemExit(f"API {endpoint} 失败: {last}")
        raise SystemExit(f"API {endpoint} 重试耗尽: {last}")
    finally:
        os.unlink(path)


def commit_meta(raw):
    header, message = raw.split("\n\n", 1)
    meta = {}
    for line in header.splitlines():
        if line.startswith(("author ", "committer ")):
            key, rest = line.split(" ", 1)
            name_email, ts, tz = rest.rsplit(" ", 2)
            name, email = name_email.split(" <")
            sign = 1 if tz[0] == "+" else -1
            offset = timedelta(hours=int(tz[1:3]), minutes=int(tz[3:5])) * sign
            meta[key] = {
                "name": name,
                "email": email.rstrip(">"),
                "date": datetime.fromtimestamp(int(ts), timezone(offset)).isoformat(),
            }
    return meta, message


def main():
    dry = "--dry-run" in sys.argv
    head = git("rev-parse", "HEAD").strip()
    base = api(f"repos/{REPO}/git/ref/heads/main", method="GET")["object"]["sha"]
    if head == base:
        print("本地与远端一致，无需发布")
        return 0
    meta, message = commit_meta(git("cat-file", "commit", "HEAD"))
    files = [l for l in git("diff", "--name-only", base, head).splitlines() if l.strip()]
    print(f"repo={REPO} base={base[:7]} head={head[:7]} files={len(files)}")

    base_tree = api(f"repos/{REPO}/git/commits/{base}", method="GET")["tree"]["sha"]
    entries = []
    for p in files:
        content = git("show", f"HEAD:{p}", binary=True)
        blob = api(f"repos/{REPO}/git/blobs", {
            "content": base64.b64encode(content).decode("ascii"),
            "encoding": "base64",
        })
        entries.append({"path": p, "mode": "100644", "type": "blob", "sha": blob["sha"]})
        print(f"  blob {p}")

    tree = api(f"repos/{REPO}/git/trees", {"base_tree": base_tree, "tree": entries})
    local_tree = git("rev-parse", "HEAD^{tree}").strip()
    if tree["sha"] != local_tree:
        raise SystemExit(f"树不一致：远端 {tree['sha']} 本地 {local_tree}，停止发布")

    commit = api(f"repos/{REPO}/git/commits", {
        "message": message, "tree": tree["sha"], "parents": [base],
        "author": meta["author"], "committer": meta["committer"],
    })
    if commit["sha"] != head:
        raise SystemExit(f"提交 SHA 不一致：远端 {commit['sha']} 本地 {head}，停止更新 ref")
    print("commit", commit["sha"], "与本地一致")

    if dry:
        print("dry-run：对象已建，未更新 ref")
        return 0
    api(f"repos/{REPO}/git/refs/heads/main", {"sha": commit["sha"], "force": False}, method="PATCH")
    subprocess.run(["git", "update-ref", "refs/remotes/origin/main", commit["sha"]], cwd=CWD, check=True)
    print("refs/heads/main 已更新，本地 origin/main 已同步")
    return 0


if __name__ == "__main__":
    sys.exit(main())