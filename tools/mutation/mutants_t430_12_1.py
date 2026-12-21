"""T-430.12.1 mutants: `next` by its first road in `tools/docs/sync.py` — the
bundle of `main` at its address, checked against its `.sha256`; the archive as
the fallback when the address answers 404, and never otherwise. The oracle is
the sync's selftest, which serves the bundle, a wrong checksum and a dead
address from a local server.
"""

DC = ["python3", "tools/docs/sync.py", "--selftest"]
SYNC = "tools/docs/sync.py"

MUTANTS = [
    # The checksum is not compared.
    ("N01", SYNC, '    if hashlib.sha256(bundle).hexdigest() != expected:\n        raise SyncError(f"{NEXT_BUNDLE} does not match', '    if False:\n        raise SyncError(f"{NEXT_BUNDLE} does not match', DC),
    # Any failure falls back to the archive, not 404 alone.
    ("N02", SYNC, "    except NotFound:\n        return \"\"", "    except SyncError:\n        return \"\"", DC),
    # A 404 does not fall back.
    ("N03", SYNC, "    except NotFound:\n        return \"\"", "    except NotFound:\n        raise", DC),
    # The first road is never taken.
    ("N04", SYNC, '            got = _from_next_bundle(client, dest)\n            if got:\n                return got\n        ref = "refs/heads/main"', '            got = ""\n            if got:\n                return got\n        ref = "refs/heads/main"', DC),
    # Another branch.
    ("N05", SYNC, 'NEXT_BRANCH = "docs-next"', 'NEXT_BRANCH = "docs"', DC),
    # The bundle is written before its checksum is read — no: the members are written even on a mismatch.
    ("N06", SYNC, '        raise SyncError(f"{NEXT_BUNDLE} does not match its .sha256 — not extracted")', '        pass', DC),
]
