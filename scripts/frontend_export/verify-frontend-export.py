import argparse
import importlib.util
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(description="Verify a private source export against independently supplied identities.")
    parser.add_argument("--directory", required=True)
    parser.add_argument("--expected-manifest-sha256", required=True)
    parser.add_argument("--expected-revision", required=True)
    parser.add_argument("--repository", help="Optional trusted local Git store for exact commit/blob/mode correspondence; no fetch or checkout.")
    args = parser.parse_args()
    specification = importlib.util.spec_from_file_location("musicalqlang_frontend_export", Path(__file__).with_name("export-frontend.py"))
    exporter = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(exporter)
    try:
        result = exporter.verify_export(args.directory, args.expected_manifest_sha256, args.expected_revision, args.repository)
    except (exporter.Refusal, OSError, ValueError, KeyError, TypeError) as error:
        print(json.dumps({"status": "REFUSED", "error": str(error)}), file=sys.stderr)
        return 1
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
