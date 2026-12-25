#!/usr/bin/env python3
"""Export an unverified stocktake worksheet and its source metadata."""

import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from datetime import datetime, timezone
from uuid import UUID


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tenant-id", required=True, type=UUID)
    parser.add_argument("--restore-id", required=True, help="Identifier of the approved restore")
    parser.add_argument("--output-root", required=True, type=Path, help="Existing private working directory")
    args = parser.parse_args()
    restore_id = args.restore_id.strip()
    if not restore_id:
        parser.error("--restore-id must identify the approved restore")
    connection = os.environ.get("PILOT_RESTORE_DATABASE_URL")
    if not connection:
        parser.error("set PILOT_RESTORE_DATABASE_URL to the approved restore connection")

    os.umask(0o077)
    folder = Path(tempfile.mkdtemp(prefix="seed-lot-opening-review.", dir=args.output_root))
    worksheet = folder / "seed-lot-opening-review.csv"
    metadata = folder / "review.json"

    try:
        with worksheet.open("wb") as file:
            subprocess.run(
                [
                    "psql", "-Xqw", "--csv", "--set=ON_ERROR_STOP=1",
                    f"--set=tenant_id={args.tenant_id}",
                    "--file", str(Path(__file__).with_name("seed_lot_opening_balance_review.sql")),
                    "--dbname", connection,
                ],
                stdout=file, check=True,
            )
        with worksheet.open(encoding="utf-8", newline="") as file:
            reader = csv.DictReader(file)
            if not reader.fieldnames or "balance_status" not in reader.fieldnames:
                raise ValueError("the stocktake worksheet header is missing")
            count = 0
            for row in reader:
                if row["balance_status"] != "unverified":
                    raise ValueError("the worksheet contains a quantity outside unverified review")
                count += 1

        metadata.write_text(json.dumps({
            "tenant_id": str(args.tenant_id),
            "restore_id": restore_id,
            "exported_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
            "record_count": count,
        }, indent=2) + "\n", encoding="utf-8")
        with (folder / "SHA256SUMS").open("w", encoding="ascii") as manifest:
            for path in (worksheet, metadata):
                with path.open("rb") as file:
                    digest = hashlib.file_digest(file, "sha256").hexdigest()
                manifest.write(f"{digest}  {path.name}\n")
    except (OSError, ValueError, subprocess.CalledProcessError):
        shutil.rmtree(folder)
        parser.exit(1, "Unable to export the worksheet from the specified restore.\n")

    print(folder)


if __name__ == "__main__":
    main()
