"""Exercise the advertised BrAPI profile against the isolated PostgreSQL API."""

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from decimal import Decimal
from pathlib import Path
from hashlib import sha256
from time import perf_counter
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import ProxyHandler, Request, build_opener
from uuid import UUID, uuid4
import csv
import io
import json
import os
import secrets
import subprocess
import sys

from brapi_pinned_schema import load_spec, validate_response, validate_schema as validate_pinned_schema


BASE = os.environ["BRAPI_FIXTURE_URL"]
HOST = urlsplit(BASE)
assert HOST.scheme == "http" and HOST.hostname == "127.0.0.1" and not HOST.path
assert os.environ["PGDATABASE"] == "aum_seedbank_pilot_passport_profile"
assert Path(os.environ["PGHOST"]).name.startswith("aum-brapi-profile.")
PASSPORT_PROFILE = os.environ.get("AUM_BRAPI_GERMPLASM_PROFILE") == "1"
OPENER = build_opener(ProxyHandler({}))
SPEC = load_spec(sys.argv[1])


def request(path, *, status=200, token=None, data=None, form=None, csv=None, method=None, parse_float=float,
            idempotency_key=None, raw_json=None, with_headers=False):
    headers = {}
    body = None
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if idempotency_key is not None:
        headers["Idempotency-Key"] = idempotency_key
    if data is not None:
        headers["Content-Type"] = "application/json"
        body = json.dumps(data).encode()
    if raw_json is not None:
        headers["Content-Type"] = "application/json"
        body = raw_json.encode()
    if form is not None:
        headers["Content-Type"] = "application/x-www-form-urlencoded"
        body = urlencode(form).encode()
    if csv is not None:
        headers["Content-Type"] = "text/csv; charset=utf-8"
        body = csv.encode()
    try:
        response = OPENER.open(Request(BASE + path, data=body, headers=headers, method=method), timeout=15)
    except HTTPError as error:
        response = error
    with response:
        assert response.status == status, (path, response.status, status)
        body = None
        if status in (200, 201) and method != "HEAD":
            assert response.headers.get_content_type() == "application/json", path
            body = json.load(response, parse_float=parse_float)
        return (body, response.headers) if with_headers else body


def validate(path, data, method="get"):
    validate_response(SPEC, path, data, method)


def validate_schema(schema, data):
    validate_pinned_schema(SPEC, schema, data)


def postgres(sql, *, runtime=False):
    command = ["psql", "-XqAt", "-v", "ON_ERROR_STOP=1"]
    if runtime:
        command.append(os.environ["DATABASE_URL"])
    return subprocess.run(command, text=True, input=sql, capture_output=True, check=True).stdout.strip()


def seed():
    emails = [f"{name}-{uuid4()}@example.test" for name in ("owner", "outside", "unassigned")]
    password = secrets.token_urlsafe(24)
    for email in emails:
        request("/api/auth/register", data={"email": email, "name": "BrAPI fixture", "password": password})
    tenants = (uuid4(), uuid4())
    organizations = (uuid4(), uuid4())
    postgres(f"""
        BEGIN;
        INSERT INTO organizations (id, name, external_issuer, external_org_id, tenant_id, status)
        VALUES ('{organizations[0]}', 'BrAPI fixture A', 'local', '{organizations[0]}', '{tenants[0]}', 'active'),
               ('{organizations[1]}', 'BrAPI fixture B', 'local', '{organizations[1]}', '{tenants[1]}', 'active');
        INSERT INTO memberships (id, user_id, organization_id, role, status)
        SELECT gen_random_uuid(), id,
               CASE WHEN email = '{emails[0]}' THEN '{organizations[0]}'::uuid ELSE '{organizations[1]}'::uuid END,
               'member', 'active'
        FROM users WHERE email IN ('{emails[0]}', '{emails[1]}');
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, permission FROM memberships m
        CROSS JOIN (VALUES ('germplasm:accession:read'), ('germplasm:accession:write'),
                           ('genotyping.read'), ('genotyping.write')) AS grants(permission);
        COMMIT;
    """)
    tokens = [request("/api/auth/login", form={"username": email, "password": password})["access_token"]
              for email in emails]
    return tokens, tenants, {"owner": emails[0], "outsider": emails[1], "password": password}


def check_pages(path, token, key, ids, official_path=None):
    for index, expected in enumerate((ids[:2], ids[2:], [])):
        payload = request(f"{path}?page={index}&pageSize=2", token=token)
        if official_path:
            validate(official_path, payload)
        assert [record[key] for record in payload["result"]["data"]] == expected, path
        assert payload["metadata"]["pagination"] == {
            "currentPage": index, "pageSize": 2, "totalCount": 3, "totalPages": 2,
        }, path


def check_seed_lot_movement_contract():
    # Validate a proposed projection independently of the unimplemented movement routes.
    fixture_path = Path(__file__).with_name("fixtures") / "seed-lot-movement-contract.json"
    fixture = json.loads(fixture_path.read_text())
    transfer = fixture["transfer"]
    before = fixture["balances_before"]
    source = transfer["fromSeedLotDbId"]
    destination = transfer["toSeedLotDbId"]
    quantity = transfer["amount"]
    assert source != destination and type(quantity) is int and quantity > 0
    expected = {source: before[source] - quantity, destination: before[destination] + quantity}
    assert expected == fixture["balances_after"]
    assert min(expected.values()) >= 0 and sum(before.values()) == sum(expected.values())

    transactions = "/seedlots/transactions"
    per_lot = "/seedlots/{seedLotDbId}/transactions"
    directions = next(parameter["schema"] for parameter in SPEC["paths"][per_lot]["get"]["parameters"]
                      if parameter.get("name") == "transactionDirection")
    assert set(directions["enum"]) == {"TO", "FROM", "BOTH"}
    write_schema = SPEC["paths"][transactions]["post"]["requestBody"]["content"]["application/json"]["schema"]
    validate_schema(write_schema, [{key: value for key, value in transfer.items() if key != "transactionDbId"}])

    transaction_results = [transfer]
    for endpoint in ("fromSeedLotDbId", "toSeedLotDbId"):
        # Schema-legal omission alone does not establish support in external clients.
        transaction_results.append({key: value for key, value in transfer.items() if key != endpoint})
    for result in transaction_results:
        page = {
            "metadata": {"pagination": {"currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1}, "status": []},
            "result": {"data": [result]},
        }
        validate(transactions, page)
        validate(per_lot, page)
    print("Validated the proposed lot-to-lot transaction contract and exact fixture balances against pinned BrAPI 2.1.")


def check_seed_lots(owner, outsider, unassigned, tenant):
    accession_path = "/api/v2/seed-bank/accessions"
    accession = request(accession_path, token=owner, data={
        "number": "LOT-PILOT-001", "name": "Lot pilot accession",
    })
    foreign = request(accession_path, token=outsider, data={
        "number": "LOT-PILOT-001", "name": "Lot pilot accession",
    })
    native = "/api/v2/germplasm/seed-lots"
    official = "/brapi/v2/seedlots"
    password = secrets.token_urlsafe(24)
    email = f"seed-lot-reviewer-{uuid4()}@example.test"
    request("/api/auth/register", data={"email": email, "name": "Seed lot reviewer", "password": password})
    postgres(f"""
        INSERT INTO memberships (id, user_id, organization_id, role, status)
        SELECT gen_random_uuid(), u.id, o.id, 'member', 'active'
        FROM users u CROSS JOIN organizations o
        WHERE u.email = '{email}' AND o.tenant_id = '{tenant}';
    """)
    reviewer = request("/api/auth/login", form={"username": email, "password": password})["access_token"]
    request(official, token=reviewer, status=403)
    postgres(f"""
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, 'germplasm:accession:read' FROM memberships m
        JOIN users u ON u.id = m.user_id WHERE u.email = '{email}';
    """)
    reviewer = request("/api/auth/login", form={"username": email, "password": password})["access_token"]
    fixture = [
        ("Pilot lot with accession", accession["id"]),
        ("Pilot lot without accession", None),
        ("Second lot with accession", accession["id"]),
    ]
    records = [request(native, token=owner, data={
        "lot_number": name, "accession_id": linked, "quantity": 100,
    }) for name, linked in fixture]
    foreign_lot = request(native, token=outsider, data={
        "lot_number": fixture[0][0], "accession_id": foreign["id"], "quantity": 100,
    })
    for lot in records:
        entry = request(f"{official}/{lot['id']}", token=owner)
        validate("/seedlots/{seedLotDbId}", entry)
        result = entry["result"]
        assert result["seedLotDbId"] == lot["id"] and result["seedLotName"] == lot["lot_number"]
        assert "amount" not in result and "units" not in result
        assert result.get("contentMixture", []) == ([
            {"germplasmDbId": accession["id"], "germplasmName": accession["name"], "mixturePercentage": 100},
        ] if lot["accession_id"] else [])
        assert request(f"{native}/{lot['id']}", token=owner) == lot
        assert request(f"{official}/{lot['id']}", token=reviewer) == entry
    request(native, token=reviewer, status=403, data={
        "lot_number": "A reader may not register seed lots", "quantity": 100,
    })
    # Check the registration and stock endpoints before any movement grants are added.
    history = f"{LOT_MOVEMENTS}/{records[0]['id']}/movements"
    for token in (reviewer, unassigned):
        request(history, token=token, status=403)
        request(LOT_REGISTRATIONS, token=token, status=403, data={
            "request_id": str(uuid4()), "accession_id": accession["id"],
            "lot_number": "Forbidden registration", "reason": "Synthetic denial check",
        })
    check_pages(official, owner, "seedLotDbId", [lot["id"] for lot in records], "/seedlots")
    filters = {
        "seedLotDbId": records[0]["id"],
        "germplasmDbId": accession["id"],
        "germplasmName": accession["name"],
    }
    for key, value in filters.items():
        page = request(f"{official}?{urlencode({key: value, 'pageSize': 1, 'page': 1})}", token=owner)
        validate("/seedlots", page)
        expected = [] if key == "seedLotDbId" else [records[2]["id"]]
        assert [row["seedLotDbId"] for row in page["result"]["data"]] == expected
        assert page["metadata"]["pagination"]["totalCount"] == (1 if key == "seedLotDbId" else 2)
    assert request(f"{official}?germplasmDbId={foreign['id']}", token=owner)["result"]["data"] == []
    assert [row["seedLotDbId"] for row in request(official, token=outsider)["result"]["data"]] == [foreign_lot["id"]]
    request(f"{official}/{records[0]['id']}", token=outsider, status=404)
    request(f"{official}/{foreign_lot['id']}", token=owner, status=404)
    request(f"{official}/{uuid4()}", token=owner, status=404)
    request(official, status=401)
    request(official, token=unassigned, status=403)
    request(f"{official}/{records[0]['id']}", token=unassigned, status=403)
    request(f"{official}?crossName=unsupported", token=owner, status=400)
    request(f"{official}?germplasmDbId=invalid", token=owner, status=400)
    request(f"{official}?pageSize=0", token=owner, status=400)
    request(f"{official}?pageSize=1001", token=owner, status=400)
    request(f"{official}?page=18446744073709551615&pageSize=2", token=owner, status=400)
    assert postgres("SELECT count(*) FROM seed_lots", runtime=True) == "0"
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant = '{tenant}';
        SELECT count(*) FROM seed_lots;
        ROLLBACK;
    """, runtime=True) == "3"
    print("Verified stable BrAPI seed lot identities, canonical accession links, paging and tenant isolation.")
    return {"id": records[0]["id"], "name": records[0]["lot_number"], "accession": accession,
            "reviewer": email, "reviewerPassword": password}


def check_native_seed_lot_movements(tenant, lot, credentials):
    postgres(f"""
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, grant_name FROM memberships m
        JOIN users u ON u.id = m.user_id
        CROSS JOIN (VALUES ('seedbank:movement:read'), ('seedbank:movement:write')) grants(grant_name)
        WHERE u.email IN ('{credentials['owner']}', '{credentials['outsider']}')
           OR (u.email = '{lot['reviewer']}' AND grant_name = 'seedbank:movement:read')
        ON CONFLICT DO NOTHING;
    """)
    owner = request("/api/auth/login", form={
        "username": credentials["owner"], "password": credentials["password"],
    })["access_token"]
    outsider = request("/api/auth/login", form={
        "username": credentials["outsider"], "password": credentials["password"],
    })["access_token"]
    reviewer = request("/api/auth/login", form={
        "username": lot["reviewer"], "password": lot["reviewerPassword"],
    })["access_token"]
    vaults = "/api/v2/seed-bank/vaults"
    vault_a, vault_b = [request(vaults, token=owner, data={"name": name})["id"]
                        for name in ("Movement test vault A", "Movement test vault B")]
    foreign_vault = request(vaults, token=outsider, data={"name": "Foreign movement vault"})["id"]
    path = f"/api/v2/seed-bank/seed-lots/{lot['id']}/movements"
    request(path, status=401)
    request(path, token=outsider, status=404)
    assert request(path, token=owner)["total"] is None

    def movement(kind, quantity, **fields):
        return {"request_id": str(uuid4()), "kind": kind, "quantity": quantity,
                "unit": "seed", "reason": "Synthetic stocktake and movement check", **fields}

    opening = movement("opening", "100", to_vault_id=vault_a,
                       stocktake_reference="Fixture stocktake A", stocktake_date="2026-12-01")
    request(path, token=reviewer, data=opening, status=403)
    receipts = [request(path, token=owner, data=opening, status=201)]
    issue = movement("issue", "15", from_vault_id=vault_a)
    receipts.append(request(path, token=owner, data=issue, status=201))
    transfer = movement("transfer", "10", from_vault_id=vault_a, to_vault_id=vault_b)
    receipts.append(request(path, token=owner, data=transfer, status=201))
    correction = movement("correction", "2", to_vault_id=vault_b)
    receipts.append(request(path, token=owner, data=correction, status=201))
    assert request(path, token=owner, data=transfer, status=201) == receipts[2]
    request(path, token=owner, data={**transfer, "quantity": "11"}, status=409)
    request(path, token=owner, data=movement("issue", "13", from_vault_id=vault_b), status=409)
    request(path, token=owner, data=movement("transfer", "1", from_vault_id=vault_a,
                                            to_vault_id=foreign_vault), status=404)
    request(path, token=owner, data=movement("receipt", "1", to_vault_id=vault_b, unit="g"), status=409)
    request(path, token=reviewer, data=movement("issue", "1", from_vault_id=vault_a), status=403)
    ledger, headers = request(path, token=reviewer, with_headers=True)
    read_id = headers[LOT_READ_HEADER]
    original_read = stock_read_receipt(tenant, read_id)
    assert json.loads(original_read)["movement_ids"] == [item["id"] for item in reversed(receipts)]
    assert ledger["lot_id"] == lot["id"] and ledger["accession_id"] == lot["accession"]["id"]
    assert ledger["total"] == "87" and ledger["unit"] == "seed"
    assert {row["vault_id"]: row["quantity"] for row in ledger["balances"]} == {vault_a: "75", vault_b: "12"}
    assert ledger["movements"] == list(reversed(receipts))
    assert all(receipt["actor"]["issuer"] == "local" and receipt["recorded_at_ms"] > 0 for receipt in receipts)
    assert postgres("SELECT count(*) FROM seedbank_lot_movements", runtime=True) == "0"
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant = '{tenant}';
        SELECT count(*), count(DISTINCT actor_subject),
            NOT has_table_privilege('seedbank_lot_movements', 'UPDATE,DELETE,TRUNCATE')
        FROM seedbank_lot_movements WHERE lot_id='{lot['id']}';
        ROLLBACK;
    """, runtime=True) == "4|1|t"
    registered = request("/brapi/v2/seedlots", token=owner)["result"]["data"]
    mass_lot = next(row["seedLotDbId"] for row in registered if row["seedLotName"] == "Second lot with accession")
    race_lot = next(row["seedLotDbId"] for row in registered if row["seedLotName"] == "0007")
    race_path = f"/api/v2/seed-bank/seed-lots/{race_lot}/movements"
    request(race_path, token=owner, data=movement("opening", "12", to_vault_id=vault_b,
            stocktake_reference="Fixture stocktake B", stocktake_date="2026-12-01"), status=201)

    def issue_eight(_):
        body = json.dumps(movement("issue", "8", from_vault_id=vault_b)).encode()
        try:
            with OPENER.open(Request(BASE + race_path, data=body, headers={
                "Authorization": f"Bearer {owner}", "Content-Type": "application/json",
            }), timeout=15) as response:
                return response.status
        except HTTPError as error:
            return error.code

    with ThreadPoolExecutor(max_workers=2) as executor:
        assert sorted(executor.map(issue_eight, range(2))) == [201, 409]
    raced = request(race_path, token=owner)
    assert raced["total"] == "4" and len(raced["movements"]) == 2
    print("Verified opening, issue, vault transfer and correction against the 87-seed oracle.")
    print("Verified one winner from concurrent 8-seed issues against 12 seeds and a 4-seed balance.")
    return {"total": ledger["total"], "vaults": ledger["balances"], "receipts": receipts, "massLot": mass_lot,
            "tenant": str(tenant), "readId": read_id, "originalRead": original_read}


def verify_restored_research_lot(lot):
    """Reconcile the original identities, vault arithmetic and receipts on the restricted restore."""
    assert urlsplit(os.environ["DATABASE_URL"]).path == "/aum_seedlot_reference_restore"
    movements = lot["movements"]
    tenant, lot_id = UUID(movements["tenant"]), UUID(lot["id"])
    rows = json.loads(postgres(f"""
        BEGIN READ ONLY;
        SET LOCAL app.current_tenant = '{tenant}';
        SELECT json_agg(json_build_object(
            'lot', l.id, 'accession', a.id, 'movement', m.id, 'unit', m.unit,
            'quantity', m.quantity_scaled, 'from', m.from_vault_id, 'to', m.to_vault_id
        ) ORDER BY m.recorded_at, m.id)
        FROM seed_lots l
        JOIN accessions a ON (a.tenant_id, a.id) = (l.tenant_id, l.accession_id)
        JOIN seedbank_lot_movements m ON (m.tenant_id, m.lot_id) = (l.tenant_id, l.id)
        WHERE l.id = '{lot_id}';
        ROLLBACK;
    """, runtime=True))
    assert len(rows) == 4
    balances = {}
    for row, receipt in zip(rows, movements["receipts"], strict=True):
        assert row["lot"] == lot["id"] and row["accession"] == lot["accession"]["id"]
        assert row["movement"] == receipt["id"] and row["unit"] == "seed"
        for side, sign in (("from", -1), ("to", 1)):
            if vault := row[side]:
                balances[vault] = balances.get(vault, 0) + sign * row["quantity"]
    assert balances == {v["vault_id"]: int(v["quantity"]) for v in movements["vaults"]}
    assert sorted(balances.values()) == [12, 75] and sum(balances.values()) == 87
    assert stock_read_receipt(tenant, movements["readId"]) == movements["originalRead"]
    reviewer = request("/api/auth/login", form={
        "username": lot["reviewer"], "password": lot["reviewerPassword"],
    })["access_token"]
    result = request(f"/brapi/v2/seedlots/{lot_id}", token=reviewer)["result"]
    assert result["seedLotDbId"] == lot["id"] and result["contentMixture"][0]["germplasmDbId"] == lot["accession"]["id"]
    assert "amount" not in result and "units" not in result
    history, headers = request(f"{LOT_MOVEMENTS}/{lot_id}/movements", token=reviewer, with_headers=True)
    assert history["movements"] == list(reversed(movements["receipts"]))
    assert history["total"] == "87" and history["unit"] == "seed"
    assert headers[LOT_READ_HEADER] != movements["readId"]
    current = json.loads(stock_read_receipt(tenant, headers[LOT_READ_HEADER]))
    assert current["lot_ids"] == [lot["id"]] and current["movement_ids"] == [m["id"] for m in history["movements"]]
    print("Matched the restored accession, lot, four movements, 75 + 12 seeds and original and fresh read receipts.")


def check_seed_lot_opening_review(owner, outsider, tenants, existing_lot):
    tenant, foreign_tenant = tenants
    source = "/api/v2/seed-bank/accessions"
    single = request(source, token=owner, data={"number": "00007"})["id"]
    no_lot = request(source, token=owner, data={"number": "LOT-REVIEW-UNMATCHED"})["id"]
    foreign = request(source, token=outsider, data={"number": "00007"})["id"]
    native = "/api/v2/germplasm/seed-lots"
    single_lot = request(native, token=owner, data={
        "lot_number": "0007", "accession_id": single, "quantity": 23,
    })["id"]
    foreign_lot = request(native, token=outsider, data={
        "lot_number": "Other lot", "accession_id": foreign, "quantity": 44,
    })["id"]
    vault = uuid4()
    ambiguous, unique, unmatched, unlinked, foreign_stock = [str(uuid4()) for _ in range(5)]
    postgres(f"""
        INSERT INTO seedbank_vaults (id, tenant_id, name, location) VALUES
          ('{vault}', '{tenant}', 'Review fixture vault', 'Building 2, Room 7');
        INSERT INTO seedbank_inventory (id, tenant_id, accession_id, vault_id, quantity) VALUES
          ('{ambiguous}', '{tenant}', '{existing_lot["accession"]["id"]}', '{vault}', 100),
          ('{unique}', '{tenant}', '{single}', '{vault}', 23),
          ('{unmatched}', '{tenant}', '{no_lot}', '{vault}', 11),
          ('{unlinked}', '{tenant}', NULL, NULL, 0),
          ('{foreign_stock}', '{foreign_tenant}', '{foreign}', NULL, 44);
    """)
    report = Path(__file__).resolve().parents[3] / "aum-backend/scripts/seed_lot_opening_balance_review.sql"

    def worksheet(scope):
        return subprocess.run([
            "psql", "-Xq", "--csv", "-v", "ON_ERROR_STOP=1", "-v", f"tenant_id={scope}",
            "-f", str(report), os.environ["DATABASE_URL"],
        ], capture_output=True, check=True).stdout

    def read(output):
        return {row["source_id"]: row for row in csv.DictReader(io.StringIO(output.decode("utf-8")))}

    unknown = uuid4()
    worksheets = {scope: worksheet(scope) for scope in (tenant, foreign_tenant, unknown)}
    rows = read(worksheets[tenant])
    assert len(rows) == 8 and {row["balance_status"] for row in rows.values()} == {"unverified"}
    assert rows[existing_lot["id"]]["recorded_quantity"] == rows[ambiguous]["recorded_quantity"] == "100"
    assert rows[existing_lot["id"]]["source"] == "germplasm_lot" and rows[unique]["source"] == "seedbank_inventory"
    assert rows[ambiguous]["same_accession_lot_count"] == "2" and not rows[ambiguous]["candidate_lot_id"]
    assert rows[unique]["same_accession_lot_count"] == "1" and rows[unique]["candidate_lot_id"] == single_lot
    assert rows[unique]["vault_id"] == str(vault) and rows[unique]["recorded_quantity"] == "23"
    assert rows[unmatched]["same_accession_lot_count"] == rows[unlinked]["same_accession_lot_count"] == "0"
    assert not rows[unlinked]["vault_id"] and not rows[unlinked]["accession_id"]
    assert not {foreign_stock, foreign_lot}.intersection(rows)
    labels = ("accession_number", "lot_number", "candidate_lot_number", "vault_name", "vault_location")
    assert tuple(rows[single_lot][label] for label in labels) == ("text:00007", "text:0007", "", "", "")
    assert tuple(rows[unique][label] for label in labels) == (
        "text:00007", "", "text:0007", "text:Review fixture vault", "text:Building 2, Room 7",
    )
    assert rows[ambiguous]["vault_name"] == "text:Review fixture vault" and not rows[ambiguous]["candidate_lot_number"]
    assert rows[unmatched]["accession_number"] == "text:LOT-REVIEW-UNMATCHED" and not rows[unmatched]["candidate_lot_number"]
    assert not any(rows[unlinked][label] for label in labels)
    foreign_row = read(worksheets[foreign_tenant])[foreign_stock]
    assert foreign_row["candidate_lot_id"] == foreign_lot
    assert tuple(foreign_row[label] for label in labels) == ("text:00007", "", "text:Other lot", "", "")
    assert read(worksheets[unknown]) == {} and worksheet(tenant) == worksheets[tenant]
    if directory := os.environ.get("BRAPI_OPENING_REVIEW_DIR"):
        for scope, output in worksheets.items():
            (Path(directory) / f"{scope}.csv").write_bytes(output)
    print("Verified the read-only opening-balance worksheet for both tenants and ambiguous, missing and unlinked rows.")


def check_passports(owner, outsider, tenant):
    accessions = "/api/v2/seed-bank/accessions"
    list_path = "/brapi/v2/germplasm"
    csv_header = "number,name,common_crop_name,germplasm_pui\n"

    expanded_header = csv_header.rstrip("\n") + (
        ",genus,species,country_of_origin_code,external_reference_source,external_reference_id\n"
    )

    def import_csv(text, token, mode="register", status=201, header=csv_header):
        return request(f"{accessions}/passports/import?mode={mode}", token=token,
                       csv=header + text, status=status)

    legacy = request(accessions, token=owner, data={"number": "0007", "name": "Rice, local"})
    incomplete = request(accessions, token=owner, data={"number": "0008"})
    assert request(f"{accessions}/{legacy['id']}/passport", token=owner) is None
    request(f"{list_path}/{legacy['id']}", token=owner, status=404)
    pui = "urn:uuid:2d8f41fb-a2ef-4e1a-bbd7-3231108d7e41"
    preview_csv = expanded_header + f'0007,"Rice, local",Rice,{pui},Oryza,sativa,ind,fixture.catalog,000R\n'
    preview = request(f"{accessions}/passports/preview?mode=enrich&include_records=true",
                      token=owner, csv=preview_csv)
    assert preview == {"valid": 1, "records": [{
        "record": 2, "number": "0007", "name": "Rice, local", "common_crop_name": "Rice",
        "germplasm_pui": pui, "genus": "Oryza", "species": "sativa",
        "country_of_origin_code": "IND", "external_reference_source": "fixture.catalog",
        "external_reference_id": "000R",
    }]}, "Expected normalized CSV values before import"
    assert request(f"{accessions}/{legacy['id']}/passport", token=owner) is None
    import_csv(f"0007,Wrong,Rice,{pui}\n", owner, mode="enrich", status=409)
    receipt = import_csv(f'0007,"Rice, local",Rice,{pui},Oryza,sativa,IND,fixture.catalog,000R\n',
                         owner, mode="enrich", header=expanded_header)
    assert receipt["imported"] == 1
    passport = request(f"{accessions}/{legacy['id']}/passport", token=owner)
    creation = passport.pop("creation")
    stored = json.loads(postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant = '{tenant}';
        SELECT json_build_object('batch_id', id, 'mode', mode, 'actor_issuer', actor_issuer,
                                 'actor_subject', actor_subject, 'recorded_at', recorded_at)
        FROM accession_passport_imports WHERE id = '{receipt['batch_id']}';
        ROLLBACK;
    """, runtime=True))
    assert datetime.fromisoformat(creation.pop("recorded_at")) == datetime.fromisoformat(stored.pop("recorded_at"))
    assert creation == stored
    assert passport == {
        "accession_id": legacy["id"], "number": "0007", "name": "Rice, local",
        "common_crop_name": "Rice", "germplasm_pui": pui,
        "genus": "Oryza", "species": "sativa", "country_of_origin_code": "IND",
        "external_reference_source": "fixture.catalog", "external_reference_id": "000R",
    }
    import_csv(f"0007,,Rice,{pui}\n", owner, mode="enrich", status=409)
    assert import_csv(
        "0009,Barley fixture,Barley,https://example.test/material/barley\n"
        '0010,"Rice ""example""",Rice,https://example.test/material/rice\n', owner
    )["imported"] == 2
    import_csv("0007,Other owner,Rice,https://example.test/material/other\n", outsider)
    import_csv(f"0011,Rollback here,Rice,https://example.test/material/next\n"
               f"0012,Already assigned,Rice,{pui}\n", owner, status=409)
    import_csv("0013,Valid,Rice,https://example.test/material/valid\n"
               "0014,Crop absent,,https://example.test/material/invalid\n", owner, status=400)
    detail = request(f"{list_path}/{legacy['id']}", token=owner)
    validate("/germplasm/{germplasmDbId}", detail)
    assert "creation" not in detail["result"]
    assert detail["result"]["germplasmDbId"] == legacy["id"]
    assert detail["result"]["germplasmName"] == "Rice, local"
    assert detail["result"]["germplasmPUI"] == pui
    assert detail["result"]["commonCropName"] == "Rice"
    optional_fields = {
        "genus": "Oryza", "species": "sativa", "countryOfOriginCode": "IND",
        "externalReferences": [{"referenceSource": "fixture.catalog", "referenceId": "000R"}],
    }
    configured = os.environ.get("AUM_BRAPI_GERMPLASM_OPTIONAL_FIELDS")
    allowed = optional_fields.keys() if configured is None else {field.strip() for field in configured.split(",")}
    expected = {key: value for key, value in optional_fields.items() if key in allowed}
    actual = {key: detail["result"][key] for key in optional_fields if key in detail["result"]}
    assert actual == expected, f"Unexpected BrAPI optional passport fields: {sorted(actual)}; expected {sorted(expected)}"
    full_list = request(list_path, token=owner)
    ids = [record["germplasmDbId"] for record in full_list["result"]["data"]]
    assert len(ids) == 3 and ids == sorted(ids) and legacy["id"] in ids
    check_pages(list_path, owner, "germplasmDbId", ids, "/germplasm")
    filters = urlencode({"accessionNumber": "0007", "commonCropName": "rice", "germplasmPUI": pui})
    assert request(f"{list_path}?{filters}", token=owner)["result"]["data"] == [detail["result"]]
    assert request(f"{list_path}?commonCropName=barley", token=owner)["result"]["data"][0]["accessionNumber"] == "0009"
    assert request(f"{list_path}?germplasmName=example", token=owner)["result"]["data"][0]["accessionNumber"] == "0010"
    request(f"{list_path}/{incomplete['id']}", token=owner, status=404)
    request(f"{list_path}/{legacy['id']}", token=outsider, status=404)
    request(f"{accessions}/{legacy['id']}/passport", token=outsider, status=404)
    assert len(request(list_path, token=outsider)["result"]["data"]) == 1
    assert postgres(
        "SELECT NOT has_table_privilege(current_user, 'accession_passports', 'UPDATE')"
        " AND NOT has_table_privilege(current_user, 'accession_passport_imports', 'DELETE')",
        runtime=True,
    ) == "t"
    assert postgres("SELECT count(*) FROM accession_passports", runtime=True) == "0"
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant = '{tenant}';
        SELECT COUNT(*) FROM accessions;
        SELECT COUNT(*) FROM accession_passports;
        SELECT COUNT(*) FROM accession_passport_imports;
        SELECT mode || ':' || record_count || ':' || (actor_subject <> '')::text
          FROM accession_passport_imports WHERE id = '{receipt['batch_id']}';
        ROLLBACK;
    """, runtime=True).splitlines() == ["4", "3", "2", "enrich:1:true"]


def check_study_references(owner, outsider, unassigned, records):
    site, season = uuid4(), uuid4()
    postgres(f"""
        INSERT INTO locations (id, name, country) VALUES ('{site}', 'North Research Field', 'India');
        INSERT INTO seasons (id, name, year) VALUES ('{season}', 'Main Season', 2026);
    """)
    trial = records[owner]["trials"]
    study = request("/api/v2/core/studies", token=owner, data={
        "name": "Grid study", "program_id": records[owner]["programs"], "trial_id": trial,
        "location_id": str(site), "season_id": str(season),
    })
    assert (study["location_id"], study["season_id"]) == (str(site), str(season))
    plots = "/api/v2/phenotyping/observation-units"
    accession = request("/api/v2/seed-bank/accessions", token=owner, data={"number": "PLOT-001"})
    labels = ("Plot R1 C1", "Plot R1 C2", "Plot R2 C1")
    ids = []
    for label in labels:
        unit = request(plots, token=owner, data={"name": label, "study_id": study["id"], "accession_id": accession["id"]})
        ids.append(unit["id"])
    request(plots, token=owner, data={
        "name": "Other study plot", "study_id": records[owner]["studies"], "accession_id": accession["id"],
    })
    request(plots, token=outsider, data={"name": "Foreign plot", "study_id": study["id"], "accession_id": accession["id"]}, status=404)
    path = "/brapi/v2/observationunits"
    scoped_path = f"{path}?studyDbId={study['id']}"
    for index, expected in enumerate((ids[:2], ids[2:], [])):
        page = request(f"{scoped_path}&page={index}&pageSize=2", token=owner)
        assert [item["observationUnitDbId"] for item in page["result"]["data"]] == expected
        assert page["metadata"]["pagination"] == {
            "currentPage": index, "pageSize": 2, "totalCount": 3, "totalPages": 2,
        }
        validate("/observationunits", page)
    detail = request(f"{path}/{ids[0]}", token=owner)
    validate("/observationunits/{observationUnitDbId}", detail)
    assert detail["result"]["observationUnitName"] == labels[0]
    assert detail["result"]["studyDbId"] == study["id"]
    assert detail["result"]["germplasmDbId"] == accession["id"]
    assert request(f"{plots}/{ids[0]}", token=owner)["id"] == detail["result"]["observationUnitDbId"]
    for filter_key, value in (("germplasmDbId", accession["id"]), ("observationUnitDbId", ids[0])):
        filtered = request(f"{scoped_path}&{filter_key}={value}", token=owner)
        assert filtered["metadata"]["pagination"]["totalCount"] == (3 if filter_key == "germplasmDbId" else 1)
    assert request(scoped_path, token=outsider)["result"]["data"] == []
    request(scoped_path, status=401)
    request(scoped_path, token=unassigned, status=403)
    request(f"{path}/{ids[0]}", token=outsider, status=404)
    request(f"{path}/{ids[0]}", token=unassigned, status=403)
    request(f"{scoped_path}&page=18446744073709551615", token=owner, status=400)

    detail = request(f"/brapi/v2/studies/{study['id']}", token=owner)
    validate("/studies/{studyDbId}", detail)
    assert detail["result"]["locationDbId"] == str(site)
    assert detail["result"]["seasons"] == [str(season)]
    assert detail["result"]["trialDbId"] == trial
    for path, key, ref, query in (
        ("locations", "locationDbId", site, {"locationName": "North Research"}),
        ("seasons", "seasonDbId", season, {"seasonName": "Main Season", "year": 2026}),
    ):
        brapi = f"/brapi/v2/{path}"
        request(brapi, status=401)
        for token in (owner, outsider):
            listing = request(f"{brapi}?{urlencode(query)}", token=token)
            validate(f"/{path}", listing)
            assert [item[key] for item in listing["result"]["data"]] == [str(ref)]
            result = request(f"{brapi}/{ref}", token=token)
            validate(f"/{path}/{{{key}}}", result)
            assert result["result"] == listing["result"]["data"][0]
        request(f"{brapi}/{uuid4()}", token=owner, status=404)
    layout_path = f"/api/v2/phenotyping/studies/{study['id']}/plot-layouts"
    csv = "plot_name,accession_number,replicate,grid_row,grid_column\nFixture grid,PLOT-001,2,3,4\n"
    preview = request(f"{layout_path}/preview", token=owner, data={"trial_id": trial, "csv": csv})
    assert preview["plots"][0]["accession_id"] == accession["id"]
    saved = request(layout_path, token=owner, status=201, data={
        "trial_id": trial, "csv": csv, "request_id": str(uuid4()), "accession_ids": [accession["id"]],
    })
    plotted = request(f"/brapi/v2/observationunits/{saved['plots'][0]['id']}", token=owner)
    validate("/observationunits/{observationUnitDbId}", plotted)
    positioned = plotted["result"]["observationUnitPosition"]
    assert positioned["observationLevel"] == {"levelName": "plot", "levelCode": "Fixture grid", "levelOrder": 4}
    assert positioned["observationLevelRelationships"] == [{"levelName": "rep", "levelCode": "2", "levelOrder": 3}]
    assert (positioned["positionCoordinateX"], positioned["positionCoordinateXType"]) == ("4", "GRID_COL")
    assert (positioned["positionCoordinateY"], positioned["positionCoordinateYType"]) == ("3", "GRID_ROW")
    listing = request(scoped_path, token=owner)
    validate("/observationunits", listing)
    assert plotted["result"] in listing["result"]["data"]
    print("Verified shared site and season reads and scoped observation-unit pages against the pinned BrAPI schemas.")
    print("Verified imported grid coordinates and replicate on the pinned BrAPI list and detail schemas.")


def check_standard_variables(owner, outsider, unassigned, records):
    root = "/api/v2/phenotyping"
    components = (
        ("traits", "traitDbId", {"name": "Plant height", "description": "Vertical extent of the upright plant"}),
        ("methods", "methodDbId", {"name": "Ruler from soil surface", "description": "Measure to the highest living vegetative point without straightening the plant"}),
        ("scales", "scaleDbId", {"name": "Centimetres", "data_type": "Numerical", "unit": "cm"}),
    )
    ids = []
    for resource, key, data in components:
        record = request(f"{root}/{resource}", token=owner, data=data)
        ids.append(record["id"])
        path = f"/brapi/v2/{resource}"
        collection = request(f"{path}?{key}={record['id']}&pageSize=1", token=owner)
        validate(f"/{resource}", collection)
        detail = request(f"{path}/{record['id']}", token=outsider)
        validate(f"/{resource}/{{{key}}}", detail)
        assert collection["result"]["data"] == [detail["result"]]
        request(path, status=401)
        request(f"{path}/{uuid4()}", token=owner, status=404)
    variable = request(f"{root}/standard-variables", token=owner, data={
        "name": "Plant height · ruler · cm", "trait_id": ids[0], "method_id": ids[1], "scale_id": ids[2],
        "external_reference": {"source": "fixture.protocol", "id": "height-001"},
    })
    path = "/brapi/v2/variables"
    listed = request(f"{path}?traitDbId={ids[0]}&methodDbId={ids[1]}&scaleDbId={ids[2]}&pageSize=1", token=owner)
    validate("/variables", listed)
    detail = request(f"{path}/{variable['id']}", token=owner)
    validate("/variables/{observationVariableDbId}", detail)
    assert listed["result"]["data"] == [detail["result"]]
    item = detail["result"]
    assert [item[part][key] for part, key in (("trait", "traitDbId"), ("method", "methodDbId"), ("scale", "scaleDbId"))] == ids
    assert item["scale"]["units"] == "cm" and item["scale"]["dataType"] == "Numerical"
    assert item["externalReferences"] == [{"referenceSource": "fixture.protocol", "referenceId": "height-001"}]
    request(path, status=401)
    request(path, token=unassigned, status=403)
    request(f"{path}/{variable['id']}", token=outsider, status=404)
    assert request(path, token=outsider)["result"]["data"] == []
    field = request(f"{root}/field-traits", token=owner, data={"name": "Plant height", "unit": "cm"})
    request(f"{root}/field-traits/{field['id']}/variable", token=owner, data={"variable_id": variable["id"]})
    accession = request("/api/v2/seed-bank/accessions", token=owner, data={"number": "VARIABLE-FIXTURE"})
    plot = request(f"{root}/observation-units", token=owner, data={"name": "Variable plot", "study_id": records[owner]["studies"], "accession_id": accession["id"]})
    observation = request(f"{root}/observations", token=owner, data={"observation_unit_id": plot["id"], "field_trait_id": field["id"], "value": "18.00"})
    official = "/observations"
    observations = "/brapi/v2" + official
    detail_path = official + "/{observationDbId}"
    detail = request(f"{observations}/{observation['id']}", token=owner)
    validate(detail_path, detail)
    read = detail["result"]
    assert read["observationVariableDbId"] == variable["id"] == observation["variable_id"]
    assert read["unit"] == observation["unit"] == "cm" and read["value"] == observation["value"] == "18.00"
    submitted = [{"observationUnitDbId": plot["id"], "observationVariableDbId": variable["id"], "value": "19.20"}]
    validate_schema(SPEC["paths"][official]["post"]["requestBody"]["content"]["application/json"]["schema"], submitted)
    accepted = request(observations, token=owner, data=submitted)
    validate(official, accepted, method="post")
    assert [(item["value"], item["unit"]) for item in accepted["result"]["data"]] == [("19.20", "cm")]
    filtered = request(f"{observations}?studyDbId={records[owner]['studies']}&observationUnitDbId={plot['id']}&observationVariableDbId={variable['id']}", token=owner)
    validate(official, filtered)
    assert [item["value"] for item in filtered["result"]["data"]] == ["18.00", "19.20"]
    print("Verified standard variable, trait, method and scale, plus BrAPI fieldbook request, response, and filtered readback.")


def main():
    discovery = request("/brapi/v2/serverinfo")
    validate("/serverinfo", discovery)
    expected_calls = {
        "serverinfo", "programs", "programs/{programDbId}", "trials", "trials/{trialDbId}",
        "studies", "studies/{studyDbId}", "plates", "plates/{plateDbId}",
        "locations", "locations/{locationDbId}", "seasons", "seasons/{seasonDbId}",
        "observationunits", "observationunits/{observationUnitDbId}",
        "traits", "traits/{traitDbId}", "methods", "methods/{methodDbId}",
        "scales", "scales/{scaleDbId}", "variables", "variables/{observationVariableDbId}",
        "observations", "observations/{observationDbId}", "events",
        "samples", "samples/{sampleDbId}",
        "references", "references/{referenceDbId}", "referencesets", "referencesets/{referenceSetDbId}",
        "maps", "maps/{mapDbId}", "maps/{mapDbId}/linkagegroups", "markerpositions",
        "variantsets", "variantsets/{variantSetDbId}", "variants", "variants/{variantDbId}",
        "callsets", "callsets/{callSetDbId}", "calls", "allelematrix",
        "crossingprojects", "crossingprojects/{crossingProjectDbId}", "plannedcrosses", "crosses", "pedigree",
        "seedlots", "seedlots/{seedLotDbId}",
    }
    if PASSPORT_PROFILE:
        expected_calls |= {"germplasm", "germplasm/{germplasmDbId}"}
    assert {call["service"] for call in discovery["result"]["calls"]} == expected_calls
    for call in discovery["result"]["calls"]:
        assert call["versions"] == ["2.1"]
        assert call["methods"] == (["GET", "POST"] if call["service"] in ("observations", "samples") else ["GET"])
        assert call["contentTypes"] == ["application/json"]
    filtered = request("/brapi/v2/serverinfo?contentType=text%2Fcsv")
    validate("/serverinfo", filtered)
    assert filtered["result"]["calls"] == []

    (owner, outsider, unassigned), tenants, credentials = seed()
    assert postgres("""
        SELECT current_user='aum_runtime' AND NOT rolsuper AND NOT rolbypassrls
        FROM pg_roles WHERE rolname=current_user;
    """, runtime=True) == "t"
    assert postgres("""
        SELECT count(*) FROM pg_class WHERE relforcerowsecurity AND relrowsecurity
        AND oid IN ('programs'::regclass, 'accessions'::regclass, 'trials'::regclass, 'studies'::regclass, 'plates'::regclass);
    """, runtime=True) == "5"

    records = {owner: {}, outsider: {}}
    for resource, native, id_key, filter_key, validated in (
        ("programs", "/api/v2/core/programs", "programDbId", "programDbId", True),
        ("trials", "/api/v2/core/trials", "trialDbId", "trialDbId", True),
        ("studies", "/api/v2/core/studies", "studyDbId", "studyDbId", True),
        ("plates", "/api/v2/genotyping/plates", "plateDbId", "plateDbId", True),
        ("germplasm", "/api/v2/seed-bank/accessions", "germplasmDbId", "germplasmDbId", False),
    ):
        if resource == "germplasm" and PASSPORT_PROFILE:
            check_passports(owner, outsider, tenants[0])
            request("/brapi/v2/germplasm", status=401)
            request("/brapi/v2/germplasm", token=unassigned, status=403)
            continue
        def register(i, token):
            fields = {"name": f"Fixture {resource} {i}"}
            if resource == "programs":
                fields.update(crop="rice")
            elif resource == "trials":
                fields.update(program_id=records[token]["programs"], common_crop_name="rice")
            elif resource == "studies" and i % 2:
                fields.update(program_id=records[token]["programs"], trial_id=records[token]["trials"])
            elif resource == "plates":
                formats = ("PLATE_96", "PLATE_384", "TUBES", None)
                fields.update(plate_format=formats[i - 1], sample_type="DNA" if i < 4 else None,
                              plate_barcode=f"00{i}")
            elif resource == "germplasm":
                fields.update(number=f"BRAPI-{i:03}", name=f"Fixture accession {i}")
            return request(native, token=token, data=fields)["id"]

        ids = sorted((register(i, owner) for i in range(1, 4)), reverse=resource == "plates")
        outside_id = register(4, outsider)
        records[owner][resource] = ids[0]
        records[outsider][resource] = outside_id
        path = f"/brapi/v2/{resource}"
        official = f"/{resource}" if validated else None
        check_pages(path, owner, id_key, ids, official)
        assert [record[id_key] for record in request(path, token=outsider)["result"]["data"]] == [outside_id]
        selected = request(f"{path}?{filter_key}={ids[0]}", token=owner)["result"]["data"]
        assert len(selected) == 1 and selected[0][id_key] == ids[0]
        assert request(f"{path}?{filter_key}={ids[0]}", token=outsider)["result"]["data"] == []
        if not validated:
            by_name = request(f"{path}?germplasmName=accession%202", token=owner)
            assert by_name["result"]["data"][0]["accessionNumber"] == "BRAPI-002"
            assert by_name["metadata"]["pagination"]["totalCount"] == 1
        detail = request(f"{path}/{ids[0]}", token=owner)
        if validated:
            validate(f"/{resource}/{{{id_key}}}", detail)
        if resource in ("programs", "trials"):
            assert detail["result"]["commonCropName"] == "rice"
        if resource == "trials":
            assert detail["result"]["programDbId"] == records[owner]["programs"]
        if resource == "studies":
            assert detail["result"]["trialDbId"] == records[owner]["trials"]
        if resource == "plates":
            plate_name = urlencode({"plateName": "Fixture plates 2"})
            by_name = request(f"{path}?{plate_name}", token=owner)
            assert len(by_name["result"]["data"]) == 1
            plate_384 = by_name["result"]["data"][0]
            assert plate_384["additionalInfo"]["aumPlateFormat"] == "PLATE_384"
            assert "plateFormat" not in plate_384
            by_barcode = request(f"{path}?plateBarcode=002", token=owner)
            assert by_barcode["result"]["data"] == [plate_384]
        assert detail["result"][id_key] == request(f"{native}/{ids[0]}", token=owner)["id"]
        assert detail["result"] == selected[0]
        request(path, status=401)
        request(path, status=403, token=unassigned)
        request(f"{path}/{ids[0]}", status=403, token=unassigned)
        request(f"{path}/{ids[0]}", status=404, token=outsider)
        request(f"{path}/{uuid4()}", status=404, token=owner)
        request(f"{path}/bad-id", status=400 if resource == "plates" else 404, token=owner)
        request(f"{path}?page=no", status=400, token=owner)

    assert postgres("SELECT (SELECT count(*) FROM programs)::text || ':' || (SELECT count(*) FROM accessions);",
                    runtime=True) == "0:0"
    expected_counts = ("3:4", "1:1") if PASSPORT_PROFILE else ("3:3", "1:1")
    for tenant, expected in zip(tenants, expected_counts, strict=True):
        assert postgres(f"""
            BEGIN;
            SET LOCAL app.current_tenant = '{tenant}';
            SELECT (SELECT count(*) FROM programs)::text || ':' || (SELECT count(*) FROM accessions);
            ROLLBACK;
        """, runtime=True) == expected
    check_study_references(owner, outsider, unassigned, records)
    check_standard_variables(owner, outsider, unassigned, records)
    check_samples(owner, outsider, records)
    check_cross_lineage(owner, outsider, records, tenants[0])
    check_plot_events(owner, outsider, records)
    assemblies = check_reference_catalog(owner, outsider, unassigned, tenants)
    maps = check_mapped_coordinates(owner, outsider, tenants, assemblies)
    dataset = check_genotype_exchange(owner, outsider, unassigned, assemblies, tenants[0])
    exact_reference = check_exact_marker_reference(owner, assemblies[0], dataset["rows"], tenants[0])
    vcf_dataset = check_vcf_exchange(owner, outsider, unassigned, assemblies, tenants[0])
    if os.environ.get("BRAPI_VCF_LIMITS") == "1":
        check_vcf_limits(owner, outsider, assemblies[0], tenants[0])
    seed_lot = check_seed_lots(owner, outsider, unassigned, tenants[0])
    check_seed_lot_movement_contract()
    check_seed_lot_opening_review(owner, outsider, tenants, seed_lot)
    public_reference = check_public_reference(owner, outsider, tenants[1], assemblies[1][0])
    public_genetic_map = check_public_genetic_map(owner, outsider, tenants[0])
    if state := os.environ.get("BRAPI_REFERENCE_BROWSER_STATE"):
        movements = check_native_seed_lot_movements(tenants[0], seed_lot, credentials)
        with os.fdopen(os.open(state, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as fixture:
            json.dump({**credentials, "assemblies": assemblies, "maps": maps, "dataset": dataset,
                       "vcfDataset": vcf_dataset, "exactMarkerReference": exact_reference,
                       "seedLot": {**seed_lot, "movements": movements}, "publicReference": public_reference,
                       "publicGeneticMap": public_genetic_map}, fixture)
    print(f"Verified {len(expected_calls) + 2} advertised operations against the pinned schema and restricted PostgreSQL.")
    if PASSPORT_PROFILE:
        print("Verified passport import, enrichment, original accession UUIDs, audit receipts and rollback.")
    else:
        print("Verified germplasm compatibility reads, pagination and tenant boundaries separately.")


def check_samples(owner, outsider, records):
    path = "/brapi/v2/samples"
    native = "/api/v2/genotyping/samples"
    accession = request("/api/v2/seed-bank/accessions", token=owner, data={"number": "BRAPI-SAMPLE-REFERENCE"})["id"]
    plot = request("/api/v2/phenotyping/observation-units", token=owner, data={
        "name": "Sample source plot", "study_id": records[owner]["studies"], "accession_id": accession,
    })["id"]
    native_plate = "/api/v2/genotyping/plates"
    plate = request(native_plate, token=owner, data={"name": "BrAPI sample plate", "plate_format": "PLATE_96"})["id"]
    second_plate = request(native_plate, token=owner, data={"name": "BrAPI sample second plate", "plate_format": "PLATE_96"})["id"]
    compatibility = request(path, token=owner, data={"name": "Native-shaped sample", "germplasm_id": accession})
    assert compatibility["name"] == "Native-shaped sample" and compatibility["germplasm_id"] == accession
    body = [{
        "sampleName": "Official sample", "sampleType": "DNA", "observationUnitDbId": plot,
        "plateDbId": plate, "well": "H12", "row": "H", "column": 12,
    }]
    validate_schema(SPEC["paths"]["/samples"]["post"]["requestBody"]["content"]["application/json"]["schema"], body)
    accepted = request(path, token=owner, data=body)
    validate("/samples", accepted, method="post")
    item, = accepted["result"]["data"]
    sample_id = item["sampleDbId"]
    assert (item["germplasmDbId"], item["observationUnitDbId"], item["plateName"], item["well"]) == (
        accession, plot, "BrAPI sample plate", "H12",
    )
    assert request(f"{native}/{sample_id}", token=owner)["germplasm_id"] == accession
    query = urlencode({"plateDbId": plate, "germplasmDbId": accession, "observationUnitDbId": plot, "pageSize": 1})
    filtered = request(f"{path}?{query}", token=owner)
    validate("/samples", filtered)
    assert filtered["result"]["data"] == [item]
    official_detail = "/samples/{sampleDbId}"
    detail = request(f"{path}/{sample_id}", token=owner)
    validate(official_detail, detail)
    assert detail["result"] == item
    request(f"{path}/{sample_id}", token=outsider, status=404)
    assert request(f"{path}?{query}", token=outsider)["result"]["data"] == []
    request(path, token=outsider, data=body, status=400)
    request(path, token=owner, data=[dict(body[0], germplasmDbId=str(uuid4()))], status=400)
    request(path, token=owner, data=[dict(body[0], column=11)], status=400)
    camel = request(path, token=owner, data={
        "sampleName": "Single object compatibility", "sampleType": "DNA", "germplasmDbId": accession,
    })
    assert camel["result"]["data"][0]["sampleName"] == "Single object compatibility"
    request(f"{native_plate}/{second_plate}/wells", token=owner, data={
        "sample_id": sample_id, "well": "A1", "request_id": str(uuid4()),
    })
    detail = request(f"{path}/{sample_id}", token=owner)["result"]
    assert "well" not in detail and "plateDbId" not in detail
    assert request(f"{path}?{query}", token=owner)["result"]["data"] == [item]
    request(f"{native_plate}/{second_plate}/wells", token=owner, data={
        "sample_id": sample_id, "well": "A2", "request_id": str(uuid4()),
    })
    ambiguous, = request(f"{path}?plateDbId={second_plate}", token=owner)["result"]["data"]
    assert ambiguous["sampleDbId"] == sample_id and "well" not in ambiguous and "plateDbId" not in ambiguous
    invalid = [dict(body[0], sampleName="Rolled back sample", well="A1", row="A", column=1), body[0]]
    request(path, token=owner, data=invalid, status=400)
    assert request(f"{path}?sampleName=Rolled+back+sample", token=owner)["result"]["data"] == []
    assert request(f"{native_plate}/{plate}/wells", token=owner)[0]["well"] == "H12"
    print("Verified BrAPI sample schema, native compatibility, atomic placement, plot and accession lineage, and ambiguous wells.")


def check_cross_lineage(owner, outsider, records, tenant):
    base = "/api/v2/germplasm"
    path = f"{base}/lineage/plans"
    project = request(f"{base}/crossing-projects", token=owner, data={
        "name": "Lineage fixture project", "program_id": records[owner]["programs"],
    })["id"]
    parents = [request("/api/v2/seed-bank/accessions", token=owner, data={"number": f"LINEAGE-{n}"})["id"]
               for n in ("MATERNAL", "PATERNAL", "REPLACEMENT", "DESCENDANT")]
    body = {
        "request_id": str(uuid4()), "crossing_project_id": project,
        "parent1_id": parents[0], "parent2_id": parents[1], "method": "BIPARENTAL",
    }
    plan = request(path, token=owner, data=body)
    assert request(path, token=owner, data=body)["id"] == plan["id"]
    project_read = request(f"/brapi/v2/crossingprojects/{project}", token=owner)
    validate("/crossingprojects/{crossingProjectDbId}", project_read)
    listing = request(f"/brapi/v2/crossingprojects?crossingProjectDbId={project}&commonCropName=rice", token=owner)
    validate("/crossingprojects", listing)
    assert listing["result"]["data"] == [project_read["result"]]
    plan_read = f"/brapi/v2/plannedcrosses?plannedCrossDbId={plan['id']}"
    pending = request(plan_read, token=owner)
    validate("/plannedcrosses", pending)
    assert pending["result"]["data"][0]["status"] == "TODO"
    request(path, token=owner, data=dict(body, request_id=str(uuid4()), parent2_id=parents[0]), status=400)
    request(f"{path}/{plan['id']}", token=outsider, status=404)
    execution = f"{path}/{plan['id']}/execute"
    input_ = {"request_id": str(uuid4()), "name": "Verified cross", "offspring_number": "LINEAGE-CHILD"}
    request(execution, token=outsider, data=input_, status=404)
    request(execution, token=owner, data=dict(input_, offspring_number="LINEAGE-PATERNAL"), status=409)
    executed = request(execution, token=owner, data=input_)
    assert request(execution, token=owner, data=input_) == executed
    rollback_plan = request(path, token=owner, data=dict(body, request_id=str(uuid4())))
    fail_at = str(uuid4())
    postgres(f"""
        CREATE FUNCTION fixture_reject_execution() RETURNS trigger LANGUAGE plpgsql AS $function$
        BEGIN
            IF NEW.request_id = '{fail_at}'::uuid THEN
                RAISE EXCEPTION 'fixture rejects final lineage link';
            END IF;
            RETURN NEW;
        END
        $function$;
        CREATE TRIGGER fixture_reject_execution BEFORE INSERT ON cross_executions
          FOR EACH ROW EXECUTE FUNCTION fixture_reject_execution();
    """)
    try:
        request(f"{path}/{rollback_plan['id']}/execute", token=owner, data={
            "request_id": fail_at, "name": "Rollback fixture cross", "offspring_number": "LINEAGE-ROLLBACK",
        }, status=500)
        assert request(f"{path}/{rollback_plan['id']}", token=owner)["execution"] is None
        assert postgres(f"""
            BEGIN; SET LOCAL app.current_tenant='{tenant}';
            SELECT count(*) FROM accessions WHERE number='LINEAGE-ROLLBACK';
            SELECT count(*) FROM crosses WHERE name='Rollback fixture cross';
            SELECT count(*) FROM pedigree;
            ROLLBACK;
        """, runtime=True) == "0\n0\n1"
    finally:
        postgres("DROP TRIGGER fixture_reject_execution ON cross_executions; DROP FUNCTION fixture_reject_execution();")
    request(execution, token=owner, data=dict(input_, request_id=str(uuid4())), status=409)
    detail = f"{path}/{plan['id']}"
    child = executed["offspring_id"]
    assert request(f"/api/v2/seed-bank/accessions/{child}", token=owner)["number"] == input_["offspring_number"]
    assert request(f"{base}/crosses/{executed['cross_id']}", token=owner)["parent1_id"] == parents[0]
    assert request(detail, token=owner)["execution"]["current_parent2_id"] == parents[1]
    correction = {
        "request_id": str(uuid4()), "expected_revision": 0,
        "parent1_id": parents[0], "parent2_id": parents[2], "reason": "Cross record confirmed",
    }
    request(f"{detail}/corrections", token=owner, data=dict(correction, parent2_id=child), status=400)
    request(f"{base}/pedigree", token=owner, data={"germplasm_id": parents[3], "parent1_id": child})
    request(f"{detail}/corrections", token=owner, data=dict(correction, parent2_id=parents[3]), status=400)
    request(f"{base}/pedigree", token=owner, data={"germplasm_id": child, "parent1_id": parents[1]}, status=400)
    revised = request(f"{detail}/corrections", token=owner, data=correction)
    assert (revised["revision"], revised["previous_parent2_id"], revised["parent2_id"]) == (1, parents[1], parents[2])
    assert request(f"{detail}/corrections", token=owner, data=correction) == revised
    assert request(detail, token=owner)["execution"]["current_parent2_id"] == parents[2]
    assert request(execution, token=owner, data=input_) == executed
    completed = request(plan_read, token=owner)
    validate("/plannedcrosses", completed)
    assert completed["result"]["data"][0]["status"] == "DONE"
    cross = request(f"/brapi/v2/crosses?crossDbId={executed['cross_id']}", token=owner)
    validate("/crosses", cross)
    assert cross["result"]["data"][0]["parent2"] == {"germplasmDbId": parents[2], "parentType": "MALE"}
    pedigree_path = f"/brapi/v2/pedigree?germplasmDbId={child}"
    pedigree = request(pedigree_path, token=owner)
    validate("/pedigree", pedigree)
    assert pedigree["result"]["data"][0]["parents"] == [
        {"germplasmDbId": parents[0], "parentType": "FEMALE"},
        {"germplasmDbId": parents[2], "parentType": "MALE"},
    ]
    assert request(pedigree_path, token=outsider)["result"]["data"] == []
    parent_pedigree = request(f"/brapi/v2/pedigree?germplasmDbId={parents[2]}&includeParents=false", token=owner)
    validate("/pedigree", parent_pedigree)
    assert parent_pedigree["result"]["data"][0]["progeny"] == [{"germplasmDbId": child, "parentType": "MALE"}]
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*), count(DISTINCT offspring_id) FROM cross_executions;
        SELECT count(*) FROM pedigree_parentage_revisions;
        SELECT count(*) FROM crosses WHERE name='Verified cross';
        ROLLBACK;
    """, runtime=True) == "1|1\n1\n1"
    print("Verified tenant-scoped plan, atomic offspring and pedigree, stable retry and attributed correction.")


def check_plot_events(owner, outsider, records):
    study = records[owner]["studies"]
    other_study = request("/api/v2/core/studies", token=owner, data={"name": "Other event study"})["id"]
    accession = request("/api/v2/seed-bank/accessions", token=owner, data={"number": "EVENT-FIXTURE"})["id"]
    plot = request("/api/v2/phenotyping/observation-units", token=owner, data={
        "name": "Event plot", "study_id": study, "accession_id": accession,
    })["id"]
    unassigned = request("/api/v2/phenotyping/observation-units", token=owner, data={
        "name": "Unassigned event plot", "study_id": study,
    })["id"]
    path = f"/api/v2/phenotyping/studies/{study}/plot-events"
    data = {"request_id": str(uuid4()), "observation_unit_id": plot, "name": "Soil temperature reading",
            "event_type": "soil_temperature", "observed_time": "2026-11-26T09:15:00+01:00",
            "measurement_value": "18.40", "measurement_unit": "°C"}
    event = request(path, token=owner, data=data)
    assert event["study_id"] == study and event["measurement_value"] == "18.40"
    assert event["observed_time"] == data["observed_time"] and event["recorded_at_ms"] > 0
    assert request(path, token=owner, data=data) == event
    request(path, token=owner, data=dict(data, measurement_value="18.5"), status=409)
    request(path, token=owner, data=dict(data, request_id=str(uuid4()), observed_time="2026-11-26T09:15:00"), status=400)
    request(path, token=owner, data=dict(data, request_id=str(uuid4()), measurement_value="NaN"), status=400)
    request(path, token=owner, data=dict(data, request_id=str(uuid4()), observation_unit_id=unassigned), status=400)
    request(path, token=outsider, data=data, status=404)
    request(f"/api/v2/phenotyping/studies/{other_study}/plot-events", token=owner,
            data=dict(data, request_id=str(uuid4())), status=400)
    assert request(f"{path}?observation_unit_id={plot}", token=owner) == [event]
    search = "/brapi/v2/events?" + urlencode({
        "studyDbId": study, "observationUnitDbId": plot, "dateRangeStart": "2026-11-26T08:00:00Z",
        "dateRangeEnd": "2026-11-26T09:00:00Z", "pageSize": 1,
    })
    exchange = request(search, token=owner)
    validate("/events", exchange)
    item, = exchange["result"]["data"]
    assert item["eventDbId"] == event["id"] and item["eventType"] == data["event_type"]
    assert item["eventDateRange"]["discreteDates"] == [data["observed_time"]]
    assert item["observationUnitDbIds"] == [plot] and item["eventParameters"][0]["value"] == "18.40"
    assert request(search, token=outsider)["result"]["data"] == []
    print("Verified attributed plot event, exact measurement, time offset, retry and scoped BrAPI event filters.")


def check_reference_catalog(owner, outsider, unassigned, tenants):
    native_sets = "/api/v2/genotyping/reference-sets"
    native_refs = "/api/v2/genotyping/references"
    sets = "/brapi/v2/referencesets"
    refs = "/brapi/v2/references"
    assemblies = []
    for version, length in (('1', 1000), ('2', 2000)):
        pui = f"https://example.test/assembly/synthetic.{version}"
        assembly = request(native_sets, token=owner, data={"name": f"Synthetic crop assembly {version}", "assembly_pui": pui})
        reference = request(native_refs, token=owner, data={"name": "chr01", "length": length, "reference_set_id": assembly["id"]})
        assemblies.append((assembly["id"], reference["id"], pui, length))

    for set_id, ref_id, pui, length in assemblies:
        listed = request(f"{sets}?" + urlencode({"assemblyPUI": pui, "pageSize": 1}), token=owner)
        validate("/referencesets", listed)
        entry, = listed["result"]["data"]
        assert (entry["referenceSetDbId"], entry["assemblyPUI"]) == (set_id, pui)
        assert entry["additionalInfo"]["accessScope"] == "organization"
        assert request(f"{native_sets}/{set_id}", token=owner)["assembly_pui"] == pui
        detail = request(f"{sets}/{set_id}", token=owner)
        validate("/referencesets/{referenceSetDbId}", detail)
        assert detail["result"] == entry
        collection = request(f"{refs}?referenceSetDbId={set_id}&minLength={length}&maxLength={length}", token=owner)
        validate("/references", collection)
        ref, = collection["result"]["data"]
        assert (ref["referenceDbId"], ref["referenceSetDbId"], ref["referenceName"], ref["length"]) == (ref_id, set_id, "chr01", length)
        detail = request(f"{refs}/{ref_id}", token=owner)
        validate("/references/{referenceDbId}", detail)
        assert detail["result"] == ref
        assert request(f"{refs}?referenceSetDbId={set_id}&referenceDbId={ref_id}&page=1&pageSize=1",
                       token=owner)["metadata"]["pagination"]["totalCount"] == 1
        request(f"{sets}/{set_id}", token=outsider, status=404)
        request(f"{refs}/{ref_id}", token=outsider, status=404)

    set_id, ref_id, _, _ = assemblies[0]
    other_set, other_ref, _, _ = assemblies[1]
    request(native_sets, token=owner, data={"name": "Duplicate", "assembly_pui": assemblies[0][2]}, status=409)
    request(native_sets, token=owner, data={"name": "Invalid identifier", "assembly_pui": "contains spaces"}, status=400)
    legacy = request(native_sets, token=owner, data={"name": "Unversioned fixture"})
    assert "assemblyPUI" not in request(f"{sets}/{legacy['id']}", token=owner)["result"]
    assert request(f"{refs}?referenceSetDbId={other_set}&referenceDbId={ref_id}", token=owner)["result"]["data"] == []
    request(f"{refs}?minLength=200&maxLength=199", token=owner, status=400)
    request(f"{refs}?page=bad", token=owner, status=400)
    request(sets, status=401)
    request(refs, token=unassigned, status=403)
    share = f"{native_sets}/{set_id}/shares"
    grant = request(share, token=owner, data={"reference_set_id": set_id, "recipient_tenant_id": str(tenants[1])})
    assert grant["granted_by"] and grant["created_at"] > 0
    shared_set = request(f"{sets}/{set_id}", token=outsider)["result"]
    assert shared_set["referenceSetDbId"] == set_id and shared_set["additionalInfo"]["accessScope"] == "shared"
    assert request(f"{refs}/{ref_id}", token=outsider)["result"]["referenceSetDbId"] == set_id
    request(f"{refs}/{other_ref}", token=outsider, status=404)
    request(f"{share}/{tenants[1]}", method="DELETE", token=owner, status=204)
    request(f"{sets}/{set_id}", token=outsider, status=404)
    assert request(f"{refs}?referenceSetDbId={set_id}", token=outsider)["result"]["data"] == []
    print("Verified versioned assembly identity, same-name sequence filters, and shared reference revocation.")
    return assemblies


def check_public_reference(owner, outsider, recipient_tenant, other_build):
    fixture = json.loads((Path(__file__).parent / "fixtures/rice-reference-source.json").read_text())
    native = "/api/v2/genotyping"
    official = "/brapi/v2"
    body = {key: fixture[key] for key in ("name", "assembly_pui", "source_uri", "source_sha256")}
    assembly = request(f"{native}/reference-sets", token=owner, data=body)
    build = assembly["id"]
    assert assembly["source_sha256"] == fixture["source_sha256"]
    assert request(f"{native}/reference-sets/{build}", token=owner) == assembly
    for invalid in (
        dict(body, source_uri="https://user:password@example.test/report"),
        dict(body, source_uri="http://example.test/report"),
        dict(body, source_sha256="invalid"),
        dict(body, source_uri=None),
        dict(body, assembly_pui=None),
    ):
        request(f"{native}/reference-sets", token=owner, data=invalid, status=400)
    set_path = f"{official}/referencesets/{build}"
    detail = request(set_path, token=owner)
    validate("/referencesets/{referenceSetDbId}", detail)
    assert detail["result"]["additionalInfo"]["sourceReportURI"] == fixture["source_uri"]
    assert detail["result"]["additionalInfo"]["sourceReportSHA256"] == fixture["source_sha256"]
    request(set_path, token=outsider, status=404)
    share = f"{native}/reference-sets/{build}/shares"
    request(share, token=owner, data={"reference_set_id": build, "recipient_tenant_id": str(recipient_tenant)})
    shared = request(set_path, token=outsider)["result"]["additionalInfo"]
    assert shared["accessScope"] == "shared" and shared["sourceReportSHA256"] == fixture["source_sha256"]
    request(f"{share}/{recipient_tenant}", method="DELETE", token=owner, status=204)
    request(set_path, token=outsider, status=404)
    legacy = request(f"{official}/referencesets/{other_build}", token=owner)["result"]
    assert "sourceReportURI" not in legacy["additionalInfo"] and "sourceReportSHA256" not in legacy["additionalInfo"]

    chromosome = request(f"{native}/references", token=owner, data={
        "name": fixture["sequence"], "length": fixture["length"], "reference_set_id": build,
    })["id"]
    group_name = fixture["sequence"]
    map_id = request(f"{native}/genome-maps/managed", token=owner, data={
        "name": fixture["name"] + " coordinate fixture", "map_pui": "urn:fixture:rice:asm3414082v1",
        "common_crop_name": "Rice", "map_type": "Physical", "unit": "bp", "reference_set_id": build,
        "groups": [{"name": group_name, "reference_id": chromosome}],
    })["id"]
    variant_set = request(f"{native}/variant-sets", token=owner, data={
        "name": "Published annotation coordinate fixture", "reference_set_id": build,
    })["id"]
    variant = request(f"{native}/variants", token=owner, data={
        "name": "NCBI Gene 136355510 interval-start test point", "variant_set_id": variant_set,
    })["id"]
    position_path = f"{native}/genome-maps/{map_id}/marker-positions"
    position = {"variant_id": variant, "linkage_group": group_name, "position": fixture["position"], "unit": "bp"}
    request(position_path, token=owner, data=position)
    request(position_path, token=owner, data=dict(position, position=fixture["length"] + 1), status=400)
    references = request(f"{official}/references/{chromosome}", token=owner)
    validate("/references/{referenceDbId}", references)
    assert references["result"]["length"] == fixture["length"]
    assert references["result"]["referenceName"] == fixture["sequence"]
    positions = request(f"{official}/markerpositions?mapDbId={map_id}", token=owner)
    validate("/markerpositions", positions)
    point, = positions["result"]["data"]
    assert point["position"] == fixture["position"] and point["variantDbId"] == variant
    request(f"{official}/maps/{map_id}", token=outsider, status=404)
    print("Verified published rice assembly provenance, sequence length and 1-based coordinate fixture.")
    assert point["additionalInfo"]["referenceDbId"] == chromosome
    return {**fixture, "build": build, "map": map_id, "sequenceId": chromosome,
            "markerId": point["additionalInfo"]["markerPositionDbId"]}


def check_public_genetic_map(owner, outsider, tenant):
    fixture = json.loads((Path(__file__).parent / "fixtures/rice-genetic-map-source.json").read_text())
    native = "/api/v2/genotyping"
    registration = f"{native}/genome-maps/managed"
    group = fixture["linkage_group"]
    body = {key: fixture[key] for key in ("name", "map_pui", "source_uri", "source_sha256")}
    body.update(common_crop_name="Rice", species="Oryza sativa", map_type="Genetic", unit="cM",
                groups=[{"name": group, "max_position": fixture["limit"]}])
    for invalid in (
        dict(body, source_uri=None),
        dict(body, source_sha256=None),
        dict(body, source_sha256="invalid"),
        dict(body, source_uri="https://user:password@example.test/map"),
    ):
        request(registration, token=owner, data=invalid, status=400)
    saved = request(registration, token=owner, data=body)
    map_id = saved["id"]
    assert saved["source_uri"] == fixture["source_uri"] and saved["source_sha256"] == fixture["source_sha256"]
    assert saved["registered_by"]["subject"]
    detail_path = f"/brapi/v2/maps/{map_id}"
    detail = request(detail_path, token=owner)
    validate("/maps/{mapDbId}", detail)
    info = detail["result"]["additionalInfo"]
    assert info["sourceReportURI"] == fixture["source_uri"] and info["sourceReportSHA256"] == fixture["source_sha256"]
    assert info["coordinateOrigin"] == 0 and "assemblyPUI" not in info
    assert detail["result"]["mapPUI"] == fixture["map_pui"] and detail["result"]["unit"] == "cM"
    found = request(f"/brapi/v2/maps?mapDbId={map_id}", token=owner)
    validate("/maps", found)
    assert found["result"]["data"] == [detail["result"]]
    request(detail_path, token=outsider, status=404)

    markers_path = f"{native}/genome-maps/{map_id}/marker-positions"
    for marker in fixture["markers"]:
        variant = request(f"{native}/variants", token=owner, data={"name": marker["name"]})["id"]
        position = dict(variant_id=variant, linkage_group=group, position=marker["coordinate"], unit="cM")
        recorded = request(markers_path, token=owner, data=position)
        assert recorded["position"] == marker["coordinate"] and recorded["actor"]["subject"]
        assert recorded["recorded_at_ms"] > 0
    request(markers_path, token=owner, data=dict(position, position=fixture["limit"] + 0.01), status=400)
    groups = request(f"{detail_path}/linkagegroups", token=owner)
    validate("/maps/{mapDbId}/linkagegroups", groups)
    linkage, = groups["result"]["data"]
    assert linkage["linkageGroupName"] == group
    assert linkage["additionalInfo"]["coordinateLimit"] == fixture["limit"]
    marker_path = f"/brapi/v2/markerpositions?mapDbId={map_id}"
    rows = request(marker_path, token=owner)
    validate("/markerpositions", rows)
    expected = {marker["name"]: marker["coordinate"] for marker in fixture["markers"]}
    assert {row["variantName"]: row["additionalInfo"]["coordinate"] for row in rows["result"]["data"]} == expected
    assert all("position" not in row and row["additionalInfo"]["unit"] == "cM" for row in rows["result"]["data"])
    assert request(marker_path, token=outsider)["result"]["data"] == []
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT source_uri, source_sha256 FROM genome_maps WHERE id='{map_id}';
        SELECT position, coordinate_verified FROM marker_positions WHERE map_id='{map_id}' ORDER BY position;
        ROLLBACK;
    """, runtime=True) == "\n".join([
        f'{fixture["source_uri"]}|{fixture["source_sha256"]}',
        *(f'{marker["coordinate"]}|t' for marker in fixture["markers"]),
    ])
    print("Verified published KRH-2 map provenance, decimal cM markers and tenant-scoped PostgreSQL storage.")
    return {**fixture, "map": map_id}


def check_mapped_coordinates(owner, outsider, tenants, assemblies):
    native = "/api/v2/genotyping"
    build, sequence, assembly, length = assemblies[0]
    other_build, other_sequence, _, _ = assemblies[1]
    map_path = f"{native}/genome-maps/managed"
    physical = {"name": "Synthetic physical map", "map_pui": "urn:fixture:physical:v1",
                "common_crop_name": "Rice", "map_type": "Physical", "unit": "bp", "reference_set_id": build,
                "groups": [{"name": "chr01", "reference_id": sequence}]}
    physical_id = request(map_path, token=owner, data=physical)["id"]
    request(map_path, token=owner, data=dict(physical, unit="cM"), status=400)
    request(map_path, token=owner, data=dict(physical, map_pui="urn:fixture:wrong-group",
            groups=[{"name": "chr01", "reference_id": other_sequence}]), status=400)
    request(map_path, token=owner, data=physical, status=409)
    genetic = {"name": "Synthetic genetic map", "map_pui": "urn:fixture:genetic:v1", "common_crop_name": "Rice",
               "map_type": "Genetic", "unit": "cM", "groups": [{"name": "LG1", "max_position": 12.5}]}
    genetic_id = request(map_path, token=owner, data=genetic)["id"]
    legacy_id = request(f"{native}/genome-maps", token=owner, data={"name": "Legacy map without declared units"})["id"]
    assert request(f"/brapi/v2/genomemaps/{legacy_id}", token=owner)["result"]["mapDbId"] == legacy_id
    assert request(f"{native}/genome-maps/legacy", token=owner) == [{"id": legacy_id, "name": "Legacy map without declared units"}]

    variants = []
    for ref_set in (build, other_build):
        variant_set = request(f"{native}/variant-sets", token=owner,
                              data={"name": "Synthetic marker set", "reference_set_id": ref_set})["id"]
        variants.append(request(f"{native}/variants", token=owner,
                                data={"name": "Synthetic plant marker", "variant_set_id": variant_set})["id"])
    command = f"{native}/genome-maps/{physical_id}/marker-positions"
    position = {"variant_id": variants[0], "linkage_group": "chr01", "position": length, "unit": "bp"}
    expected = request(command, token=owner, data=position)
    assert expected["position"] == length and expected["map_id"] == physical_id
    assert expected["actor"]["subject"] and expected["recorded_at_ms"] > 0
    for invalid in (dict(position, variant_id=variants[1]), dict(position, position=length + 1),
                    dict(position, position=0), dict(position, position=1.5), dict(position, unit="cM"),
                    dict(position, linkage_group="missing")):
        request(command, token=owner, data=invalid, status=400)
    request(f"{native}/markerpositions", token=owner, data={"variant_id": variants[0], "map_id": physical_id,
            "linkage_group_name": "chr01", "position": length}, status=400)
    request(f"{native}/markerpositions", token=owner, data={"variant_id": variants[0], "map_id": str(uuid4()),
            "linkage_group_name": "chr01", "position": length}, status=400)
    request(f"{native}/genome-maps/{genetic_id}/marker-positions", token=owner,
            data={"variant_id": variants[0], "linkage_group": "LG1", "position": 3.125, "unit": "cM"})

    official = "/brapi/v2"
    assert request(f"{official}/maps?mapPUI=urn:fixture:wrong-group", token=owner)["result"]["data"] == []
    listed = request(f"{official}/maps?commonCropName=Rice&type=Physical", token=owner)
    validate("/maps", listed)
    physical_view, = listed["result"]["data"]
    assert physical_view["mapDbId"] == physical_id and physical_view["unit"] == "bp"
    assert physical_view["additionalInfo"]["assemblyPUI"] == assembly
    detail = request(f"{official}/maps/{physical_id}", token=owner)
    validate("/maps/{mapDbId}", detail)
    assert detail["result"] == physical_view
    request(f"{official}/maps/{legacy_id}", token=owner, status=404)
    path = f"{official}/maps/{physical_id}/linkagegroups"
    groups = request(path, token=owner)
    validate("/maps/{mapDbId}/linkagegroups", groups)
    group, = groups["result"]["data"]
    assert group["linkageGroupName"] == "chr01" and group["maxPosition"] == length
    assert group["additionalInfo"]["referenceDbId"] == sequence
    markers = f"{official}/markerpositions?mapDbId={physical_id}&linkageGroupName=chr01&minPosition={length}"
    rows = request(markers, token=owner)
    validate("/markerpositions", rows)
    point, = rows["result"]["data"]
    assert point["position"] == length and point["variantDbId"] == variants[0]
    assert request(markers + "&pageSize=1&page=1", token=owner)["result"]["data"] == []
    request(markers + "&maxPosition=0", token=owner, status=400)
    rows = request(f"{official}/markerpositions?mapDbId={genetic_id}", token=owner)
    validate("/markerpositions", rows)
    point, = rows["result"]["data"]
    assert point.get("position") is None and point["additionalInfo"]["coordinate"] == 3.125
    assert point["additionalInfo"]["unit"] == "cM"
    request(f"{official}/maps/{physical_id}", token=outsider, status=404)
    share = f"{native}/reference-sets/{build}/shares"
    request(share, token=owner, data={"reference_set_id": build, "recipient_tenant_id": str(tenants[1])})
    assert request(path, token=outsider)["result"]["data"][0]["additionalInfo"]["referenceDbId"] == sequence
    assert request(markers, token=outsider)["result"]["data"] == []
    request(command, token=outsider, data=position, status=404)
    request(f"{share}/{tenants[1]}", token=owner, method="DELETE", status=204)
    request(path, token=outsider, status=404)
    assert postgres(f"""
        SELECT NOT has_table_privilege(current_user,'marker_positions','UPDATE')
           AND NOT has_table_privilege(current_user,'genome_maps','DELETE');
        BEGIN; SET LOCAL app.current_tenant='{tenants[0]}';
        SELECT count(*), bool_and(coordinate_actor->>'subject'<>'') FROM marker_positions
        WHERE map_id='{physical_id}' AND coordinate_verified; ROLLBACK;
    """, runtime=True) == "t\n1|t"
    print("Verified managed maps, same-build physical coordinates, exact fractional cM, and scoped sharing.")
    return {"physical": physical_id, "genetic": genetic_id, "variant": variants[0],
            "otherVariant": variants[1], "recipient": str(tenants[1])}


def check_exact_marker_reference(owner, assembly, variants, tenant):
    native = "/api/v2/genotyping"
    build, sequence, _, length = assembly
    second = request(f"{native}/references", token=owner, data={
        "name": "chr02", "reference_set_id": build, "length": length,
    })["id"]
    correct = "Chromosome 1 alias"
    wrong = "Chromosome 2 alias"
    map_id = request(f"{native}/genome-maps/managed", token=owner, data={
        "name": "Exact sequence physical map", "map_pui": "urn:fixture:exact-marker-reference",
        "common_crop_name": "Rice", "map_type": "Physical", "unit": "bp", "reference_set_id": build,
        "groups": [{"name": correct, "reference_id": sequence}, {"name": wrong, "reference_id": second}],
    })["id"]
    command = f"{native}/genome-maps/{map_id}/marker-positions"
    point = {"variant_id": variants[0], "linkage_group": correct, "position": 1, "unit": "bp"}
    request(command, token=owner, data=dict(point, linkage_group=wrong), status=400)
    # Bypass HTTP using the same restricted role to prove the database invariant.
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        DO $check$
        DECLARE violation text;
        BEGIN
            INSERT INTO marker_positions (id,tenant_id,variant_id,map_id,linkage_group_name,position,
                                          coordinate_verified,coordinate_actor,coordinate_recorded_at)
            VALUES (gen_random_uuid(),'{tenant}','{variants[0]}','{map_id}','{wrong}',1,true,
                    '{{"subject":"fixture"}}',clock_timestamp());
            RAISE EXCEPTION 'Unexpected physical reference accepted';
        EXCEPTION WHEN check_violation THEN
            GET STACKED DIAGNOSTICS violation = CONSTRAINT_NAME;
            IF violation <> 'mapped_marker_reference_match' THEN
                RAISE;
            END IF;
        END;
        $check$;
        SELECT count(*) FROM marker_positions WHERE map_id='{map_id}';
        ROLLBACK;
    """, runtime=True) == "0"
    saved = request(command, token=owner, data=point)
    rows = request(f"/brapi/v2/markerpositions?mapDbId={map_id}", token=owner)
    validate("/markerpositions", rows)
    marker, = rows["result"]["data"]
    assert marker["variantDbId"] == variants[0] and marker["linkageGroupName"] == correct
    assert marker["additionalInfo"]["referenceDbId"] == sequence
    assert marker["additionalInfo"]["markerPositionDbId"] == saved["id"]
    migration = (Path(__file__).resolve().parents[3] /
                 "aum-backend/capabilities/aum-genotyping/migrations/014_marker_reference_identity.sql").read_text()
    previous_id = uuid4()
    assert postgres(f"""
        BEGIN;
        ALTER TABLE marker_positions DISABLE TRIGGER verified_marker_reference;
        INSERT INTO marker_positions (id,tenant_id,variant_id,map_id,linkage_group_name,position,
                                      coordinate_verified,coordinate_actor,coordinate_recorded_at)
        VALUES ('{previous_id}','{tenant}','{variants[0]}','{map_id}','{wrong}',1,true,
                '{{"subject":"earlier-fixture"}}',clock_timestamp());
        {migration}
        {migration}
        SELECT count(*) FROM marker_positions
        WHERE id='{previous_id}' AND linkage_group_name='{wrong}'
          AND coordinate_actor->>'subject'='earlier-fixture';
        ROLLBACK;
    """) == "1"
    print("Verified physical marker sequence identity within the same assembly and exact BrAPI readback.")
    return {"map": map_id, "variant": variants[1], "correct": correct, "wrong": wrong, "sequence": sequence}


def check_vcf_exchange(owner, outsider, unassigned, assemblies, tenant):
    endpoint = "/api/v2/genotyping/genotype-datasets/vcf"
    reference, contig, assembly, _ = assemblies[0]
    labels = ["PlantA", "PlantB", "PlantC"]
    ids = {}
    accession = request("/api/v2/seed-bank/accessions", token=owner,
                        data={"number": "VCF-reference-fixture"})["id"]
    expected_mapping = []
    for index, label in enumerate(labels):
        name = f"Registered sample {index + 1}"
        linked_accession = accession if index == 0 else None
        ids[label] = request("/api/v2/genotyping/samples", token=owner,
                             data={"name": name, "germplasm_id": linked_accession})["id"]
        expected_mapping.append({"label": label, "sample_id": ids[label], "sample_name": name,
                                 "accession_id": linked_accession})
    vcf = (Path(__file__).parent / "fixtures/plant-genotypes.vcf").read_bytes().decode("utf-8")
    oracle = [["0/0", "0/1", "."], ["1/1", "0|1", "1|0"],
              ["0/.", "0/0", "1/1"], ["0/1", "1/0", "0/0"]]
    body = {"request_id": str(uuid4()), "name": "Synthetic VCF dataset",
            "reference_set_id": reference, "sample_ids": ids, "vcf": vcf}
    digest = sha256(vcf.encode()).hexdigest()
    preview = request(f"{endpoint}/preview", token=owner, data=body)
    assert preview["source"] == {"format": "VCFv4.2", "sha256": digest}
    assert (preview["assembly_pui"], preview["sample_count"], preview["variant_count"],
            preview["call_count"], preview["missing_count"]) == (assembly, 3, 4, 11, 1)
    assert "sample_mapping" not in preview
    review_path = f"{endpoint}/preview?include_sample_mapping=true"
    assert request(review_path, token=owner, data=body) == dict(preview, sample_mapping=expected_mapping)
    request(review_path, token=outsider, data=body, status=400)
    foreign_id = request("/api/v2/genotyping/samples", token=outsider,
                         data={"name": "Foreign sample"})["id"]
    request(review_path, token=owner, data=dict(body, sample_ids=dict(ids, PlantA=foreign_id)), status=400)
    writer_email = f"vcf-writer-{uuid4()}@example.test"
    writer_password = secrets.token_urlsafe(24)
    request("/api/auth/register", data={"email": writer_email, "name": "Write-only VCF fixture",
                                        "password": writer_password})
    postgres(f"""
        WITH membership AS (
            INSERT INTO memberships (id,user_id,organization_id,role,status)
            SELECT gen_random_uuid(),u.id,o.id,'member','active' FROM users u CROSS JOIN organizations o
            WHERE u.email='{writer_email}' AND o.tenant_id='{tenant}' RETURNING id
        ) INSERT INTO membership_permissions (membership_id,permission)
          SELECT id,'genotyping.write' FROM membership;
    """)
    writer = request("/api/auth/login", form={"username": writer_email, "password": writer_password})["access_token"]
    assert request(review_path, token=writer, data=body) == preview
    commit = dict(body, expected_manifest_sha256=preview["manifest_sha256"])
    request(endpoint, token=owner, data=dict(commit, expected_manifest_sha256="0" * 64), status=409)
    swapped = dict(ids, PlantA=ids["PlantB"], PlantB=ids["PlantA"])
    request(endpoint, token=owner, data=dict(commit, sample_ids=swapped), status=409)
    # All record positions are valid. Only the declared dictionary length is wrong.
    wrong_length = vcf.replace("length=1000>", "length=1001>")
    assert wrong_length != vcf
    request(f"{endpoint}/preview", token=owner, data=dict(body, vcf=wrong_length), status=400)
    request(endpoint, token=owner, data=dict(commit, vcf=wrong_length), status=400)
    quoted_meta = vcf.replace("length=1000>", 'length=1000,description="ignored, length=999">')
    request(f"{endpoint}/preview", token=owner, data=dict(body, vcf=quoted_meta))
    without_length = vcf.replace("ID=chr01,length=1000", "ID=chr01")
    request(f"{endpoint}/preview", token=owner, data=dict(body, vcf=without_length))
    for invalid in (
        dict(body, reference_set_id=assemblies[1][0]),
        dict(body, sample_ids=dict(ids, PlantB=str(uuid4()))),
        dict(body, sample_ids={"PlantA": ids["PlantA"], "PlantB": ids["PlantB"]}),
        dict(body, vcf=vcf.replace("VCFv4.2", "VCFv4.3")),
        dict(body, vcf=vcf.replace("chr01\t1000\t", "chr01\t1001\t")),
        dict(body, vcf=vcf.replace("\tPASS\t", "\tLowQual\t", 1)),
        dict(body, vcf=vcf.replace("\t0|1\t", "\t2|1\t", 1)),
        dict(body, vcf=vcf.replace("\tC\tG\t", "\tC\tG,T\t", 1)),
        dict(body, vcf=vcf.replace("length=1000>", "length=0>")),
        dict(body, vcf=vcf.replace("length=1000>", "length=1000,length=1000>")),
        dict(body, vcf=vcf.replace("length=1000>\n", "length=1000>\n##contig=<ID=chr01>\n")),
    ):
        request(f"{endpoint}/preview", token=owner, data=invalid, status=400)
        request(endpoint, token=owner, data=dict(invalid, expected_manifest_sha256=preview["manifest_sha256"]),
                status=400)
    request(f"{endpoint}/preview", token=outsider, data=body, status=400)
    request(f"{endpoint}/preview", token=unassigned, data=body, status=403)
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM genotype_datasets WHERE request_id='{body["request_id"]}';
        ROLLBACK;
    """, runtime=True) == "0"
    with ThreadPoolExecutor(max_workers=2) as executor:
        saved, replay = executor.map(lambda _: request(endpoint, token=owner, data=commit), range(2))
    assert saved == replay and saved["source"] == preview["source"]
    assert saved["actor"]["subject"] and saved["recorded_at_ms"] > 0
    identifier = saved["variant_set_id"]
    assert request(f"/api/v2/genotyping/genotype-datasets/{identifier}", token=owner) == saved
    request(f"/api/v2/genotyping/genotype-datasets/{identifier}", token=outsider, status=404)
    matrix_path = f"/brapi/v2/allelematrix?variantSetDbId={identifier}"
    matrix = request(matrix_path, token=owner)
    validate("/allelematrix", matrix)
    columns = matrix["result"]["callSetDbIds"]
    assert matrix["result"]["dataMatrices"][0]["dataMatrix"] == oracle
    denied = request(matrix_path, token=outsider)["result"]
    assert denied["variantSetDbIds"] == [] and denied["dataMatrices"] == []
    variants = request(f"/brapi/v2/variants?variantSetDbId={identifier}&referenceDbId={contig}", token=owner)
    assert [variant["start"] for variant in variants["result"]["data"]] == [0, 10, 20, 999]
    call_sets = request(f"/brapi/v2/callsets?variantSetDbId={identifier}", token=owner)["result"]["data"]
    assert [(row["callSetDbId"], row["sampleDbId"]) for row in call_sets] == list(zip(columns, ids.values()))
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM calls WHERE dataset_id='{identifier}';
        ROLLBACK;
    """, runtime=True) == "11"
    print("Verified VCF preview, source digest, scoped PostgreSQL import, retry and independent BrAPI matrix.")
    return {**body, "id": identifier, "oracle": oracle, "sourceSha256": digest,
            "sampleMapping": expected_mapping}


def check_vcf_limits(owner, outsider, assembly_record, tenant):
    reference_set, reference, assembly, length = assembly_record
    assert length >= 1000
    endpoint = "/api/v2/genotyping/genotype-datasets/vcf"
    byte_limit, variant_limit, sample_limit = 1024 * 1024, 1000, 128
    labels = [f"ScaleSample{column:03}" for column in range(sample_limit)]
    ids = {label: str(uuid4()) for label in labels}
    sample_values = ",\n".join(f"('{sample}', '{tenant}', '{label}')" for label, sample in ids.items())
    postgres(f"INSERT INTO samples (id,tenant_id,name) VALUES {sample_values};")

    def genotype(row, column):
        if (row, column) == (variant_limit - 1, sample_limit - 1):
            return "."
        return ("0/0", "0|1", "1/1", "0/.")[(row + column * 3) % 4]

    def file_text(sample_labels, rows):
        header = "#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\t"
        records = []
        for row in range(rows):
            cells = "\t".join(genotype(row, column) for column in range(len(sample_labels)))
            records.append(f"chr01\t{row + 1}\tscale-marker-{row + 1}\tA\tT\t.\tPASS\t.\tGT\t{cells}\n")
        return (f"##fileformat=VCFv4.2\n##reference={assembly}\n##contig=<ID=chr01,length={length}>\n"
                + header + "\t".join(sample_labels) + "\n" + "".join(records))

    vcf = file_text(labels, variant_limit)
    source_prefix = "##source="
    padding = byte_limit - len(vcf.encode()) - len(source_prefix) - 1
    assert padding > 0
    vcf = vcf.replace("#CHROM\t", source_prefix + "a" * padding + "\n#CHROM\t", 1)
    assert len(vcf.encode()) == byte_limit
    body = {"request_id": str(uuid4()), "name": "Synthetic VCF at pilot limits",
            "reference_set_id": reference_set, "sample_ids": ids, "vcf": vcf}
    extra_label = "ScaleSample128"
    invalid_inputs = (
        dict(body, request_id=str(uuid4()), vcf=vcf + "\n"),
        dict(body, request_id=str(uuid4()), vcf=file_text(labels, variant_limit + 1)),
        dict(body, request_id=str(uuid4()), vcf=file_text(labels + [extra_label], 1),
             sample_ids=dict(ids, **{extra_label: str(uuid4())})),
    )
    for invalid in invalid_inputs:
        request(f"{endpoint}/preview", token=owner, data=invalid, status=400)
        request(endpoint, token=owner, data=invalid, status=400)
    oversized_request = dict(body, request_id=str(uuid4()), name="x" * (7 * byte_limit))
    for path in (f"{endpoint}/preview", endpoint):
        request(path, token=owner, data=oversized_request, status=413)

    start = perf_counter()
    preview = request(f"{endpoint}/preview?include_sample_mapping=true", token=owner, data=body)
    preview_seconds = perf_counter() - start
    call_count = variant_limit * sample_limit - 1
    counts = (preview["sample_count"], preview["variant_count"], preview["call_count"], preview["missing_count"])
    assert counts == (sample_limit, variant_limit, call_count, 1)
    assert preview["source"]["sha256"] == sha256(vcf.encode()).hexdigest()
    assert preview["sample_mapping"] == [
        {"label": label, "sample_id": ids[label], "sample_name": label, "accession_id": None}
        for label in labels
    ]
    start = perf_counter()
    saved = request(endpoint, token=owner, data=dict(body, expected_manifest_sha256=preview["manifest_sha256"]))
    import_seconds = perf_counter() - start
    assert saved["source"] == preview["source"] and saved["call_count"] == call_count
    dataset = saved["variant_set_id"]
    request(f"/api/v2/genotyping/genotype-datasets/{dataset}", token=outsider, status=404)

    def matrix_page(row_page, column_page):
        parameters = {"variantSetDbId": dataset, "dimensionVariantPage": row_page, "dimensionVariantPageSize": 100,
                      "dimensionCallSetPage": column_page, "dimensionCallSetPageSize": 100}
        payload = request(f"/brapi/v2/allelematrix?{urlencode(parameters)}", token=owner)
        validate("/allelematrix", payload)
        result = payload["result"]
        assert result["pagination"] == [
            {"dimension": "VARIANTS", "page": row_page, "pageSize": 100, "totalCount": 1000, "totalPages": 10},
            {"dimension": "CALLSETS", "page": column_page, "pageSize": 100, "totalCount": 128, "totalPages": 2},
        ]
        rows = range(row_page * 100, min(row_page * 100 + 100, variant_limit))
        columns = range(column_page * 100, min(column_page * 100 + 100, sample_limit))
        assert result["dataMatrices"][0]["dataMatrix"] == [[genotype(row, column) for column in columns] for row in rows]
        variants = request(f"/brapi/v2/variants?variantSetDbId={dataset}&page={row_page}&pageSize=100",
                           token=owner)["result"]["data"]
        assert [(item["start"], item["referenceDbId"]) for item in variants] == [(row, reference) for row in rows]
        assert result["variantDbIds"] == [item["variantDbId"] for item in variants]
        call_sets = request(f"/brapi/v2/callsets?variantSetDbId={dataset}&page={column_page}&pageSize=100",
                            token=owner)["result"]["data"]
        assert [item["sampleDbId"] for item in call_sets] == [ids[labels[column]] for column in columns]
        assert result["callSetDbIds"] == [item["callSetDbId"] for item in call_sets]

    start = perf_counter()
    matrix_page(0, 0)
    matrix_page(9, 1)
    read_seconds = perf_counter() - start
    mapping_url = f"/brapi/v2/callsets?variantSetDbId={dataset}&pageSize={sample_limit}"
    mapping = request(mapping_url, token=owner)
    validate("/callsets", mapping)
    assert [(row["callSetName"], row["sampleDbId"]) for row in mapping["result"]["data"]] == [
        (label, ids[label]) for label in labels
    ]
    assert request(mapping_url, token=outsider)["result"]["data"] == []
    rejected_ids = ",".join(f"'{invalid['request_id']}'" for invalid in (*invalid_inputs, oversized_request))
    assert postgres(f"""
        BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM variants WHERE variant_set_id='{dataset}';
        SELECT count(*) FROM call_sets WHERE variant_set_id='{dataset}';
        SELECT count(*) FROM calls WHERE dataset_id='{dataset}';
        SELECT count(*) FROM genotype_datasets WHERE request_id IN ({rejected_ids});
        ROLLBACK;
    """, runtime=True) == f"{variant_limit}\n{sample_limit}\n{call_count}\n0"
    print(f"VCF limits: {byte_limit} bytes, {variant_limit} variants, {sample_limit} samples, {call_count} calls. "
          f"Local preview {preview_seconds:.2f}s, import {import_seconds:.2f}s, two matrix pages with axis checks {read_seconds:.2f}s.")


def check_genotype_exchange(owner, outsider, unassigned, assemblies, tenant):
    endpoint = "/api/v2/genotyping/genotype-datasets"
    build, contig, assembly_pui, _ = assemblies[0]
    _, wrong_contig, _, _ = assemblies[1]
    titles = ["Pilot sample A", "Pilot sample B", "Pilot sample C"]
    samples = []
    for title in titles:
        sample = request("/api/v2/genotyping/samples", token=owner, data={"name": title})["id"]
        samples.append({"sample_id": sample, "label": title})
    variants = [{"label": f"Plant marker {i+1}","reference_id": contig,"start": i * 10,
                 "reference_bases": "A", "alternate_bases": ["T", "G"]} for i in range(4)]
    def gt(alleles, phased=False):
        return {"alleles": alleles, "phased": phased}
    rows = [[gt([0, 0]), gt([0, 1]), None], [gt([1, 1]), gt([0, 2], True), gt([2])],
            [gt([0, None]), gt([2, 1, 0]), gt([0, 0])], [gt([None,None]), gt([1, 0]), gt([2, 2])]]
    oracle = [["0/0", "0/1", "."], ["1/1", "0|2", "2"],
              ["0/.", "2/1/0", "0/0"], ["./.", "1/0", "2/2"]]
    payload = {"request_id": str(uuid4()), "manifest_version": 1, "name": "Synthetic genotype dataset",
               "reference_set_id": build,"samples": samples,"variants": variants,"genotypes": rows}
    invalid_samples = [dict(samples[0], sample_id=str(uuid4())), *samples[1:]]
    invalid_variants = [dict(variants[0], reference_id=wrong_contig), *variants[1:]]
    request(endpoint, token=owner, data=dict(payload, samples=invalid_samples), status=400)
    request(endpoint, token=owner, data=dict(payload, variants=invalid_variants), status=400)
    request(endpoint, token=owner, data=dict(payload, genotypes=[[[1]], *rows[1:]]), status=422)
    with ThreadPoolExecutor(max_workers=2) as executor:
        accepted, repeated = executor.map(lambda _: request(endpoint, token=owner, data=payload), range(2))
    assert accepted == repeated
    dataset = accepted["variant_set_id"]
    assert accepted["sample_count"] == 3 and accepted["variant_count"] == 4 and accepted["call_count"] == 11
    assert accepted["assembly_pui"] == assembly_pui
    assert accepted["recorded_at_ms"] > 0 and accepted["actor"]["subject"] and len(accepted["manifest_sha256"]) == 64
    assert request(endpoint, token=owner, data=payload) == accepted
    assert request(f"{endpoint}/{dataset}", token=owner) == accepted
    request(f"{endpoint}/{dataset}", token=outsider, status=404)
    request(endpoint, token=owner, data=dict(payload, name="Modified manifest"), status=409)
    request(endpoint, token=outsider, data=dict(payload, request_id=str(uuid4())), status=400)
    official = "/brapi/v2"
    detail = request(f"{official}/variantsets/{dataset}", token=owner)
    validate("/variantsets/{variantSetDbId}", detail)
    assert detail["result"]["variantCount"] == 4 and detail["result"]["callSetCount"] == 3
    assert detail["result"]["referenceSetDbId"] == build
    vs = request(f"{official}/variantsets?referenceSetDbId={build}", token=owner)
    validate("/variantsets", vs)
    assert [value["variantSetDbId"] for value in vs["result"]["data"]] == [dataset]
    matrix_path = f"{official}/allelematrix?variantSetDbId={dataset}"
    matrix = request(matrix_path, token=owner)
    validate("/allelematrix", matrix)
    result = matrix["result"]
    assert result["dataMatrices"][0]["dataMatrix"] == oracle and result["variantSetDbIds"] == [dataset]
    column_ids, row_ids = result["callSetDbIds"], result["variantDbIds"]
    assert len(set(column_ids)) == 3 and len(set(row_ids)) == 4
    variants_read = request(f"{official}/variants?variantSetDbId={dataset}&referenceDbId={contig}", token=owner)
    validate("/variants", variants_read)
    assert [row["variantDbId"] for row in variants_read["result"]["data"]] == row_ids
    assert [row["end"]-row["start"] for row in variants_read["result"]["data"]] == [1] * 4
    detail = request(f"{official}/variants/{row_ids[0]}", token=owner)
    validate("/variants/{variantDbId}", detail)
    assert detail["result"]["variantNames"] == ["Plant marker 1"] and detail["result"]["alternateBases"] == ["T","G"]
    callsets = request(f"{official}/callsets?variantSetDbId={dataset}", token=owner)
    validate("/callsets", callsets)
    assert [row["callSetDbId"] for row in callsets["result"]["data"]] == column_ids
    assert [row["sampleDbId"] for row in callsets["result"]["data"]] == [sample["sample_id"] for sample in samples]
    detail = request(f"{official}/callsets/{column_ids[0]}", token=owner)
    validate("/callsets/{callSetDbId}", detail)
    assert detail["result"]["callSetName"] == titles[0]
    calls = request(f"{official}/calls?variantSetDbId={dataset}&callSetDbId={column_ids[1]}", token=owner)
    validate("/calls", calls)
    assert [item["genotypeValue"] for item in calls["result"]["data"]] == [row[1] for row in oracle]
    assert [item["variantDbId"] for item in calls["result"]["data"]] == row_ids
    sub = request(matrix_path + "&dimensionVariantPage=1&dimensionVariantPageSize=2&dimensionCallSetPage=1&dimensionCallSetPageSize=1", token=owner)
    validate("/allelematrix", sub)
    assert sub["result"]["variantDbIds"] == row_ids[2:] and sub["result"]["callSetDbIds"] == column_ids[1:2]
    assert sub["result"]["dataMatrices"][0]["dataMatrix"] == [["2/1/0"], ["1/0"]]
    assert request(matrix_path + "&preview=true", token=owner)["result"]["dataMatrices"] == []
    request(matrix_path, status=401)
    request(matrix_path, token=unassigned, status=403)
    assert request(matrix_path, token=outsider)["result"]["variantSetDbIds"] == []
    request(f"{official}/variantsets/{dataset}", token=outsider, status=404)
    request(f"{official}/variants/{row_ids[0]}", token=outsider, status=404)
    request(f"{official}/callsets/{column_ids[0]}", token=outsider, status=404)
    assert request(f"{official}/calls?variantSetDbId={dataset}", token=outsider)["result"]["data"] == []
    legacy = request("/api/v2/genotyping/allele-matrices", token=owner, data={"name":"Older named export"})["id"]
    assert request(f"{official}/allelematrix/{legacy}", token=owner)["result"]["matrixDbId"] == legacy
    request(f"{official}/allelematrix/{legacy}", token=outsider, status=404)
    assert postgres(f"""BEGIN; SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM genotype_datasets;
        SELECT count(*) FROM calls WHERE dataset_id='{dataset}'; ROLLBACK;""", runtime=True) == "1\n11"
    print("Verified atomic normalized genotype import, durable digest and replay, independent matrix cells, and tenant isolation.")
    return {"id": dataset,"title": payload["name"],"samples": titles,"columns": column_ids,"rows": row_ids,
            "sampleIds": [sample["sample_id"] for sample in samples], "referenceSet": build, "sequence": contig,
            "oracle": oracle,"manifest": accepted["manifest_sha256"],"assembly": assembly_pui}


TRANSACTIONS = "/brapi/v2/seedlots/transactions"
LOT_MOVEMENTS = "/api/v2/seed-bank/seed-lots"
LOT_READ_HEADER = "X-Seed-Lot-Read-Id"


def stock_read_receipt(tenant, receipt):
    return postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{UUID(str(tenant))}';
        SELECT to_jsonb(r) FROM seedbank_lot_reads r WHERE id='{UUID(receipt)}';
        ROLLBACK;
    """, runtime=True)


def verify_stock_reads(tenant, other_tenant, lot, second_lot, transaction, reviewer, outsider, reviewer_email):
    history = f"{LOT_MOVEMENTS}/{lot}/movements"
    lot_route = f"/brapi/v2/seedlots/{lot}"
    per_lot = f"{lot_route}/transactions?transactionDirection=FROM&transactionDbId={transaction}"
    collection = f"{TRANSACTIONS}?transactionDbId={transaction}"
    stock_list = f"/brapi/v2/seedlots?seedLotDbId={lot}"
    receipts = {}
    for route, surface in ((history, "native_history"), (per_lot, "brapi_lot_transactions"),
                           (collection, "brapi_transactions"), (stock_list, "brapi_stock_list"),
                           (lot_route, "brapi_stock_detail")):
        body, headers = request(route, token=reviewer, with_headers=True)
        read_id = headers.get(LOT_READ_HEADER)
        assert read_id, (route, "Expected a stock read receipt ID")
        serialized = stock_read_receipt(tenant, read_id)
        evidence = json.loads(serialized)
        assert evidence["id"] == read_id and evidence["tenant_id"] == str(tenant)
        actor = postgres(f"SELECT id FROM users WHERE email='{reviewer_email}'")
        assert evidence["actor_issuer"] and evidence["actor_subject"] == actor
        assert datetime.fromisoformat(evidence["recorded_at"]).tzinfo is not None
        assert evidence["source"] == surface
        if route == history:
            assert evidence["lot_ids"] == [lot]
            assert evidence["movement_ids"] == [item["id"] for item in body["movements"]]
        elif route in (collection, per_lot):
            assert evidence["lot_ids"] == sorted([lot, second_lot])
            assert evidence["movement_ids"] == [transaction]
        else:
            assert evidence["lot_ids"] == [lot] and evidence["movement_ids"] == []
        assert stock_read_receipt(other_tenant, read_id) == ""
        receipts[read_id] = serialized
    before = postgres("SELECT count(*) FROM seedbank_lot_reads;")
    for route in (history, per_lot, collection, stock_list, lot_route):
        _, headers = request(route, token=reviewer, method="HEAD", with_headers=True)
        assert LOT_READ_HEADER not in headers
    for route, token, status in (
        (history, outsider, 404),
        (per_lot, outsider, 404),
        (collection, outsider, 200),
        (collection, None, 401),
        (f"{TRANSACTIONS}?transactionDbId={uuid4()}", reviewer, 200),
        (f"/brapi/v2/seedlots?seedLotDbId={uuid4()}", reviewer, 200),
    ):
        _, headers = request(route, token=token, status=status, with_headers=True)
        assert LOT_READ_HEADER not in headers
    assert postgres("SELECT count(*) FROM seedbank_lot_reads;") == before
    assert postgres("""
        SELECT NOT has_table_privilege('seedbank_lot_reads', 'UPDATE')
           AND NOT has_table_privilege('seedbank_lot_reads', 'DELETE')
           AND NOT has_table_privilege('seedbank_lot_reads', 'TRUNCATE')
           AND (SELECT relrowsecurity AND relforcerowsecurity FROM pg_class
                WHERE oid='seedbank_lot_reads'::regclass)
           AND NOT EXISTS (SELECT FROM seedbank_lot_reads)
    """, runtime=True) == "t"
    postgres("REVOKE INSERT ON seedbank_lot_reads FROM aum_runtime")
    try:
        for route in (history, per_lot, collection, stock_list, lot_route):
            _, headers = request(route, token=reviewer, status=500, with_headers=True)
            assert LOT_READ_HEADER not in headers
    finally:
        postgres("GRANT INSERT ON seedbank_lot_reads TO aum_runtime")
    assert postgres("SELECT count(*) FROM seedbank_lot_reads;") == before
    print("Verified five attributed stock read paths, tenant scope, and denial with receipt writes unavailable.")
    return receipts


def verify_read_only_transactions(state):
    calls = {call["service"]: call["methods"] for call in request("/brapi/v2/serverinfo")["result"]["calls"]}
    assert calls["seedlots/transactions"] == ["GET"]
    assert calls["seedlots/{seedLotDbId}/transactions"] == ["GET"]
    owner = request("/api/auth/login", form={
        "username": state["owner"], "password": state["password"],
    })["access_token"]
    batch = state["batch"]
    request(TRANSACTIONS, token=owner, data=batch["payload"], idempotency_key=batch["key"], status=405)
    existing, headers = request(
        f"{TRANSACTIONS}?seedLotDbId={batch['destination']}", token=owner, with_headers=True,
    )
    assert stock_read_receipt(state["tenant"], headers[LOT_READ_HEADER])
    assert {row["transactionDbId"] for row in existing["result"]["data"]} == {
        row["transactionDbId"] for row in batch["response"]["result"]["data"]
    }
    # The browser sent the same return transfer three times across two uncertain responses.
    source, destination = UUID(state["destination"]), UUID(state["source"])
    returned = postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{UUID(state["tenant"])}';
        SELECT id, quantity_scaled, unit, actor_issuer, actor_subject, (extract(epoch FROM recorded_at)*1000)::bigint
        FROM seedbank_lot_movements
        WHERE lot_id='{source}' AND to_lot_id='{destination}' AND kind='lot_transfer';
        ROLLBACK;
    """, runtime=True)
    for lot, expected in ((source, "5"), (destination, "82")):
        ledger = request(f"{LOT_MOVEMENTS}/{lot}/movements", token=owner)
        assert ledger["total"] == expected and ledger["reconciliation"]["movement_count"] == 3
        movement = ledger["movements"][0]
        assert movement["reason"] == "Return two seeds from the exchange lot"
        assert returned == f"{movement['id']}|2|seed|local|{state['transfer']['actor']['subject']}|{movement['recorded_at_ms']}"
    print("Verified one PostgreSQL return transfer, both balances and the original actor and timestamp after API restart.")
    print("Confirmed the read-only profile retains the original transfers and disables submission.")
    verify_invalid_stock_is_withheld(state, owner)


def verify_invalid_stock_is_withheld(state, owner):
    # Last operation in the disposable restore. Simulate invalid imported records
    # that the normal API rejects, without altering any original movement.
    assert postgres("SELECT current_database()", runtime=True) == "aum_seedlot_exchange_restore"
    tenant, source, destination = (UUID(state[key]) for key in ("tenant", "source", "destination"))
    vault = UUID(request("/api/v2/seed-bank/vaults", token=owner,
                         data={"name": "Isolated empty vault"})["id"])
    postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{tenant}';
        INSERT INTO seedbank_lot_movements
          (tenant_id, id, lot_id, unit, kind, from_vault_id, to_vault_id,
           quantity_scaled, reason, actor_issuer, actor_subject)
        VALUES ('{tenant}', gen_random_uuid(), '{source}', 'g', 'receipt', NULL, '{vault}',
                1, 'Mixed units', 'fixture', 'invalid-import'),
               ('{tenant}', gen_random_uuid(), '{destination}', 'seed', 'issue', '{vault}', NULL,
                1, 'Underfunded vault', 'fixture', 'invalid-import');
        COMMIT;
    """, runtime=True)
    counts = f"""
        BEGIN;
        SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM seedbank_lot_reads;
        SELECT count(*) FROM seedbank_lot_movements;
        ROLLBACK;
    """
    before = postgres(counts, runtime=True)
    for lot in (source, destination):
        for path in (f"{LOT_MOVEMENTS}/{lot}/movements", f"/brapi/v2/seedlots/{lot}",
                     f"/brapi/v2/seedlots?seedLotDbId={lot}"):
            _, headers = request(path, status=500, token=owner, with_headers=True)
            assert LOT_READ_HEADER not in headers
        request(f"{LOT_MOVEMENTS}/{lot}/movements", status=409, token=owner, data={
            "request_id": str(uuid4()), "kind": "receipt", "unit": "seed", "quantity": "1",
            "to_vault_id": str(vault), "reason": "Must not mask inconsistent positions",
        })
        # A healthy source must not be debited when only its destination is invalid.
        request(f"{LOT_MOVEMENTS}/{state['batch']['source']}/movements", status=409, token=owner, data={
            "request_id": str(uuid4()), "kind": "lot_transfer", "unit": "seed", "quantity": "1",
            "from_vault_id": state["vault"], "to_vault_id": str(vault), "to_lot_id": str(lot),
            "reason": "Refuse transfer into inconsistent stock",
        })
    assert postgres(counts, runtime=True) == before
    print("Native and BrAPI reads withheld mixed units and underfunded vaults without issuing receipts.")


def verify_transfer(state, *, restored):
    source, destination = state["source"], state["destination"]
    transfer = state["transfer"]
    owner = request("/api/auth/login", form={
        "username": state["owner"], "password": state["password"],
    })["access_token"]
    reviewer = request("/api/auth/login", form={
        "username": state["reviewer"], "password": state["reviewerPassword"],
    })["access_token"]
    registered = state["vault_registration"]
    assert request(VAULTS, token=owner, data=registered["payload"]) == registered["vault"]
    assert registered["vault"] in request(VAULTS, token=reviewer)
    registration = state["registration"]
    saved = registration["receipt"]
    assert request(LOT_REGISTRATIONS, token=owner, data=registration["payload"], status=201) == saved
    assert request(f"/api/v2/germplasm/seed-lots/{saved['lot_id']}/registration", token=reviewer) == saved
    unopened = request(f"/brapi/v2/seedlots/{saved['lot_id']}", token=reviewer)["result"]
    assert unopened["seedLotName"] == saved["lot_number"] and "amount" not in unopened
    assert unopened["contentMixture"][0]["germplasmDbId"] == saved["accession_id"]
    query = f"transactionDbId={transfer['id']}"
    page = request(f"{TRANSACTIONS}?{query}&pageSize=1", token=owner)
    validate("/seedlots/transactions", page)
    assert page["metadata"]["pagination"] == {
        "currentPage": 0, "pageSize": 1, "totalCount": 1, "totalPages": 1,
    }
    projection, = page["result"]["data"]
    assert projection == {
        "transactionDbId": transfer["id"], "fromSeedLotDbId": source,
        "toSeedLotDbId": destination, "amount": 7, "units": "seed",
        "transactionTimestamp": projection["transactionTimestamp"],
    }
    stamp = datetime.fromisoformat(projection["transactionTimestamp"])
    assert abs(stamp.timestamp() * 1000 - transfer["recorded_at_ms"]) <= 1
    for lot, directions, balance in ((source, {"FROM", "BOTH"}, "80"), (destination, {"TO", "BOTH"}, "7")):
        history = request(f"{LOT_MOVEMENTS}/{lot}/movements", token=reviewer)
        assert history["total"] == balance
        assert history["movements"][0] == transfer and len(history["movements"]) == 2
        assert history.get("reconciliation") == {
            "movement_count": 2, "opening": "87" if lot == source else "0",
            "received": "0", "issued": "0", "correction_in": "0", "correction_out": "0",
            "transfer_in": "7" if lot == destination else "0",
            "transfer_out": "7" if lot == source else "0", "relocated": "0",
        }, "Expected exact all-history stock reconciliation for each side of the transfer"
        detail = request(f"/brapi/v2/seedlots/{lot}", token=reviewer)
        validate("/seedlots/{seedLotDbId}", detail)
        assert detail["result"]["amount"] == int(balance) and detail["result"]["units"] == "seed"
        assert request(f"{TRANSACTIONS}?seedLotDbId={lot}", token=owner)["result"]["data"] == [projection]
        for direction in ("TO", "FROM", "BOTH"):
            result = request(f"/brapi/v2/seedlots/{lot}/transactions?transactionDirection={direction}&{query}",
                             token=reviewer)
            validate("/seedlots/{seedLotDbId}/transactions", result)
            assert result["result"]["data"] == ([projection] if direction in directions else [])
    if restored:
        for receipt, original in state["stockReads"].items():
            assert stock_read_receipt(state["tenant"], receipt) == original
        print("Recovered the original stock read receipts after PostgreSQL restore.")
        assert request(f"{LOT_MOVEMENTS}/{source}/movements", data=state["payload"],
                       token=owner, status=201) == transfer
        print("Restored both balances, BrAPI directions and the original idempotent receipt from PostgreSQL.")
        batch = state["batch"]
        replay = request(TRANSACTIONS, token=owner, data=batch["payload"], idempotency_key=batch["key"])
        assert replay == batch["response"]
        assert request(f"{LOT_MOVEMENTS}/{batch['source']}/movements", token=owner)["total"] == "3"
        assert request(f"{LOT_MOVEMENTS}/{batch['destination']}/movements", token=owner)["total"] == "7"
        print("Replayed the attributed BrAPI transfer batch from the restore without changing either balance.")
        for batch in state.get("brapijs", []):
            verify_brapijs_batch(state, owner, reviewer, batch)


LOT_REGISTRATIONS = "/api/v2/germplasm/seed-lots/registrations"


def register_physical_lot(owner, reviewer, outsider, tenant, accession, legacy):
    payload = {"request_id": str(uuid4()), "accession_id": accession, "lot_number": "LOT-0007",
               "reason": "Synthetic identity from label 0007"}
    def register():
        return request(LOT_REGISTRATIONS, token=owner, data=payload, status=201)
    with ThreadPoolExecutor(max_workers=2) as workers:
        futures = [workers.submit(register) for _ in range(2)]
        first, replay = (future.result() for future in futures)
    assert first == replay and first["recorded_at_ms"] > 0
    assert all(first[k] == v for k, v in payload.items())
    assert first["actor_issuer"] == "local" and first["actor_subject"]
    lot = UUID(first["lot_id"])
    path = f"/api/v2/germplasm/seed-lots/{lot}/registration"
    assert request(path, token=reviewer) == first
    request(path, token=outsider, status=404)
    assert request(f"/api/v2/germplasm/seed-lots/{legacy}/registration", token=owner) is None
    request(LOT_REGISTRATIONS, token=reviewer, data=payload, status=403)
    request(LOT_REGISTRATIONS, token=outsider, data=payload, status=404)
    request(LOT_REGISTRATIONS, data=payload, status=401)
    for change, code in (({"reason": "Changed"}, 409), ({"request_id": str(uuid4())}, 409),
                         ({"lot_number": " "}, 400), ({"quantity": 100}, 422)):
        request(LOT_REGISTRATIONS, token=owner, data=payload | change, status=code)
    retired = request("/api/v2/seed-bank/accessions", token=owner, data={"number": "CLOSED-LOT"})["id"]
    request(f"/api/v2/germplasm/accessions/{retired}/retire", token=owner, data={"reason": "other", "note": "Fixture"})
    request(LOT_REGISTRATIONS, token=owner, status=409,
            data=payload | {"request_id": str(uuid4()), "accession_id": retired})
    # Withhold the receipt grant after the lot insert. The whole registration must roll back.
    postgres("REVOKE INSERT ON seed_lot_registrations FROM aum_runtime")
    try:
        request(LOT_REGISTRATIONS, token=owner, status=500, data=payload | {
            "request_id": str(uuid4()), "lot_number": "ATOMIC-FAILURE",
        })
    finally:
        postgres("GRANT INSERT ON seed_lot_registrations TO aum_runtime")
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*), max(l.quantity) FROM seed_lots l
          LEFT JOIN seed_lot_registrations r ON (r.tenant_id,r.lot_id)=(l.tenant_id,l.id)
          WHERE l.lot_number='LOT-0007';
        SELECT count(*) FROM seed_lots WHERE lot_number='ATOMIC-FAILURE';
        SELECT count(*) FROM seedbank_lot_movements WHERE lot_id='{lot}';
        SELECT has_table_privilege('seed_lot_registrations','UPDATE,DELETE,TRUNCATE');
        SET LOCAL app.current_tenant='{uuid4()}';
        SELECT count(*) FROM seed_lot_registrations;
        ROLLBACK;
    """, runtime=True) == "1|0\n0\n0\nf\n0"
    print("Verified one attributed registration, scoped replay, no synthetic stock and restricted access.")
    return {"payload": payload, "receipt": first}


VAULTS = "/api/v2/seed-bank/vaults"


def register_vault(owner, reviewer, outsider, tenant):
    payload = {"name": "Room 1", "location": "Synthetic site A", "request_id": str(uuid4()),
               "reason": "Opening stocktake location"}
    request(VAULTS, data=payload, status=401)
    request(VAULTS, token=reviewer, data=payload, status=403)
    request(VAULTS + "/", token=reviewer, data={"name": "Denied"}, status=403)
    with ThreadPoolExecutor(max_workers=2) as pool:
        first, replay = list(pool.map(lambda _: request(VAULTS, token=owner, data=payload), range(2)))
    assert first == replay
    receipt = first["registration"]
    assert receipt["request_id"] == payload["request_id"] and receipt["reason"] == payload["reason"]
    assert receipt["actor_issuer"] == "local" and receipt["actor_subject"] and receipt["recorded_at_ms"] > 0
    assert request(f"{VAULTS}/{first['id']}", token=owner) == first
    assert "registration" not in request(f"{VAULTS}/{first['id']}", token=reviewer)
    assert all("registration" not in row for row in request(VAULTS, token=reviewer))
    request(f"{VAULTS}/{first['id']}", token=outsider, status=404)
    assert first["id"] not in [row["id"] for row in request(VAULTS, token=outsider)]
    for change, code in (({"location": "Changed"}, 409), ({"request_id": str(uuid4()), "name": "ROOM 1"}, 409),
                         ({"capacity": -2}, 400), ({"name": " "}, 400), ({"reason": ""}, 400),
                         ({"location": ""}, 400), ({"temperature": -18}, 422)):
        request(VAULTS, token=owner, data=payload | change, status=code)
    other = request(VAULTS, token=owner, data=payload | {"location": "Synthetic site B", "request_id": str(uuid4())})
    assert other["id"] != first["id"]
    postgres("REVOKE INSERT ON seedbank_vault_registrations FROM aum_runtime")
    try:
        request(VAULTS, token=owner, status=500, data=payload | {"request_id": str(uuid4()), "name": "Rollback"})
    finally:
        postgres("GRANT INSERT ON seedbank_vault_registrations TO aum_runtime")
    postgres("REVOKE SELECT ON seedbank_vault_registrations FROM aum_runtime")
    try:
        request(VAULTS, token=owner, status=500)
        request(f"{VAULTS}/{first['id']}", token=owner, status=500)
    finally:
        postgres("GRANT SELECT ON seedbank_vault_registrations TO aum_runtime")
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM seedbank_vaults WHERE name IN ('Rollback','Room 1');
        SELECT count(*) FROM seedbank_vault_registrations WHERE request_id='{payload["request_id"]}';
        SELECT has_table_privilege('seedbank_vault_registrations','UPDATE,DELETE,TRUNCATE');
        SET LOCAL app.current_tenant='{uuid4()}';
        SELECT count(*) FROM seedbank_vault_registrations;
        ROLLBACK;
    """, runtime=True) == "2\n1\nf\n0"
    print("Verified scoped vault registration, retry, rollback and error handling.")
    return {"payload": payload, "vault": first}


def verify_brapijs_batch(state, owner, reviewer, batch):
    unit = batch["payload"][0]["units"]
    source_total, destination_total = batch["balances"]
    # Supply only this disposable actor and request. Never pass the database
    # credentials, fixture passwords or bearer on the command line.
    run = subprocess.run(
        ["node", Path(__file__).with_name("brapi-seed-lot-client.mjs"), os.environ["BRAPI_JS_BUNDLE"]],
        input=json.dumps({"base": BASE, "token": owner, "key": batch["key"],
                          "payload": batch["payload"], "balances": batch["balances"]}),
        env={"PATH": os.environ["PATH"]}, text=True, stdout=subprocess.PIPE, timeout=30, check=True,
    )
    result = json.loads(run.stdout)
    reads = result["reads"]
    assert len(reads) == len(set(reads)) == 5
    for read_id in reads:
        assert stock_read_receipt(state["tenant"], read_id)
    receipts = result["receipts"]
    assert [row["amount"] for row in receipts] == [row["amount"] for row in batch["payload"]]
    assert all(datetime.fromisoformat(row["transactionTimestamp"]).tzinfo for row in receipts)
    if "receipts" in batch:
        assert receipts == batch["receipts"]
    else:
        batch["receipts"] = receipts
    for field, total in (("fromSeedLotDbId", source_total), ("toSeedLotDbId", destination_total)):
        lot = batch["payload"][0][field]
        history = request(f"{LOT_MOVEMENTS}/{lot}/movements", token=reviewer)
        assert history["unit"] == unit and history["total"] == total and len(history["movements"]) == 3
        moves = {row["id"]: row for row in history["movements"] if row["kind"] == "lot_transfer"}
        for index, receipt in enumerate(receipts):
            move = moves[receipt["transactionDbId"]]
            assert move["brapi_batch_id"] == batch["key"] and move["brapi_batch_index"] == index
            assert move["reason"] == batch["payload"][index]["transactionDescription"]
            assert move["unit"] == unit and move["quantity"] == str(receipt["amount"])
    print(f"BrAPI.js 2.0.3 verified two transfer IDs, both directions, five read receipts "
          f"and {source_total}/{destination_total} {unit} balances.")


def seed_lot_exchange(state_path):
    discovery = request("/brapi/v2/serverinfo")
    validate("/serverinfo", discovery)
    calls = {call["service"]: call["methods"] for call in discovery["result"]["calls"]}
    assert set(calls["seedlots/transactions"]) == {"GET", "POST"}
    assert calls["seedlots/{seedLotDbId}/transactions"] == ["GET"]
    (owner, outsider, unassigned), (tenant, other_tenant), credentials = seed()
    request(TRANSACTIONS, status=401)
    request(TRANSACTIONS, token=unassigned, status=403)
    request(TRANSACTIONS, token=owner, status=403)
    lot = check_seed_lots(owner, outsider, unassigned, tenant)
    reviewer_email = lot["reviewer"]
    postgres(f"""
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, grant_name FROM memberships m
        JOIN users u ON u.id = m.user_id
        CROSS JOIN (VALUES ('seedbank:movement:read'), ('seedbank:movement:write')) grants(grant_name)
        WHERE u.email IN ('{credentials['owner']}', '{credentials['outsider']}')
        ON CONFLICT DO NOTHING;
    """)
    owner, outsider = [request("/api/auth/login", form={
        "username": credentials[name], "password": credentials["password"],
    })["access_token"] for name in ("owner", "outsider")]
    reviewer = request("/api/auth/login", form={
        "username": reviewer_email, "password": lot["reviewerPassword"],
    })["access_token"]
    registrations = "/api/v2/germplasm/seed-lots"
    accession = lot["accession"]["id"]
    vault_registration = register_vault(owner, reviewer, outsider, tenant)
    registration = register_physical_lot(owner, reviewer, outsider, tenant, accession, lot["id"])
    source = lot["id"]
    destination, = (item["id"] for item in request(registrations, token=owner)
                    if item["lot_number"] == "Second lot with accession")
    vault, other_vault = [
        request("/api/v2/seed-bank/vaults", token=token, data={"name": "Exchange fixture vault"})["id"]
        for token in (owner, outsider)
    ]

    def create(name, linked=accession, legacy_quantity=0):
        return request(registrations, token=owner, data={
            "lot_number": name, "accession_id": linked, "quantity": legacy_quantity,
        })["id"]

    def record(kind, amount, *, unit="seed", **fields):
        return {"request_id": str(uuid4()), "kind": kind, "quantity": amount, "unit": unit,
                "reason": "Synthetic lot transfer acceptance", **fields}

    def open_lot(lot_id, amount, unit="seed"):
        return request(f"{LOT_MOVEMENTS}/{lot_id}/movements", token=owner, status=201, data=record(
            "opening", amount, unit=unit, to_vault_id=vault,
            stocktake_date="2026-12-01", stocktake_reference="Synthetic transfer opening count",
        ))

    open_lot(source, "87")
    open_lot(destination, "0")
    # Identity readers still see the lot, without the restricted movement balance.
    result, headers = request(f"/brapi/v2/seedlots/{source}", token=reviewer, with_headers=True)
    assert "amount" not in result["result"] and LOT_READ_HEADER not in headers
    assert "units" not in request(f"/brapi/v2/seedlots?seedLotDbId={source}", token=reviewer)["result"]["data"][0]
    zero = request(f"/brapi/v2/seedlots/{destination}", token=owner)
    validate("/seedlots/{seedLotDbId}", zero)
    assert zero["result"].get("amount") == 0 and zero["result"].get("units") == "seed", zero
    postgres(f"""
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, 'seedbank:movement:read' FROM memberships m
        JOIN users u ON u.id = m.user_id WHERE u.email = '{reviewer_email}';
    """)
    reviewer = request("/api/auth/login", form={
        "username": reviewer_email, "password": lot["reviewerPassword"],
    })["access_token"]
    native = f"{LOT_MOVEMENTS}/{source}/movements"
    pending = create("Pending exchange stocktake", legacy_quantity=123)
    mass = create("Mass exchange stock")
    mass_target = create("Mass exchange destination")
    open_lot(mass, "9223372036854.775807", "g")
    open_lot(mass_target, "0", "g")
    other_accession = request("/api/v2/seed-bank/accessions", token=owner, data={
        "number": "EXCHANGE-DIFFERENT-ACCESSION", "name": "Different exchange accession",
    })
    mismatched = create("Different accession lot", other_accession["id"])
    foreign, = request(registrations, token=outsider)
    foreign = foreign["id"]
    payload = record("lot_transfer", "7", from_vault_id=vault, to_vault_id=vault, to_lot_id=destination)
    for changed, expected in (
        ({"to_lot_id": source}, 400), ({"to_lot_id": pending}, 409), ({"to_lot_id": mass}, 409),
        ({"to_lot_id": mismatched}, 409), ({"to_lot_id": foreign}, 404),
        ({"to_vault_id": other_vault}, 404), ({"quantity": "88"}, 409),
    ):
        request(native, data=payload | changed, token=owner, status=expected)
    request(native, data=payload, token=reviewer, status=403)
    request(native, data=payload, token=outsider, status=404)
    with ThreadPoolExecutor(max_workers=2) as workers:
        first, replay = workers.map(lambda _: request(native, data=payload, token=owner, status=201), range(2))
    assert first == replay and first["id"] == payload["request_id"]
    assert first["to_lot_id"] == destination and first["actor"]["subject"]
    request(native, data=payload | {"reason": "Different payload"}, token=owner, status=409)
    request(f"{TRANSACTIONS}?programDbId={uuid4()}", token=owner, status=400)
    request(f"{TRANSACTIONS}?pageSize=0", token=owner, status=400)
    request(f"/brapi/v2/seedlots/{source}/transactions?seedLotDbId={destination}", token=owner, status=400)
    request(f"/brapi/v2/seedlots/{source}/transactions?transactionDirection=IN", token=owner, status=400)
    request(f"/brapi/v2/seedlots/{source}/transactions", token=outsider, status=404)
    request(f"/brapi/v2/seedlots/{foreign}/transactions", token=owner, status=404)
    assert request(f"{TRANSACTIONS}?transactionDbId={first['id']}", token=outsider)["result"]["data"] == []
    assert request(f"{TRANSACTIONS}?page=1&pageSize=1", token=owner)["result"]["data"] == []

    # Full-range fractional grams catch a projection that silently rounds through a float.
    exact_mass = "9223372036854.775807"
    move_mass = record("lot_transfer", exact_mass, unit="g",
                       from_vault_id=vault, to_vault_id=vault, to_lot_id=mass_target)
    request(f"{LOT_MOVEMENTS}/{mass}/movements", data=move_mass, token=owner, status=201)
    query = f"{TRANSACTIONS}?transactionDbId={move_mass['request_id']}"
    validate("/seedlots/transactions", request(query, token=owner))
    result, = request(query, token=owner, parse_float=Decimal)["result"]["data"]
    assert result["amount"] == Decimal(exact_mass) and result["units"] == "g"
    assert request(f"{LOT_MOVEMENTS}/{mass}/movements", token=owner)["total"] == "0"
    assert request(f"{LOT_MOVEMENTS}/{mass_target}/movements", token=owner)["total"] == exact_mass
    assert request(f"{LOT_MOVEMENTS}/{mass}/movements", token=owner)["reconciliation"]["transfer_out"] == exact_mass
    assert request(f"{LOT_MOVEMENTS}/{mass_target}/movements", token=owner)["reconciliation"]["transfer_in"] == exact_mass
    assert request(f"{LOT_MOVEMENTS}/{pending}/movements", token=owner)["reconciliation"] is None
    lot_page = request(f"/brapi/v2/seedlots?germplasmDbId={accession}", token=reviewer)
    validate("/seedlots", lot_page)
    projected = {row["seedLotDbId"]: row for row in request(
        f"/brapi/v2/seedlots?germplasmDbId={accession}", token=reviewer, parse_float=Decimal,
    )["result"]["data"]}
    assert projected[source]["amount"] == 80 and projected[destination]["amount"] == 7
    assert projected[mass_target]["amount"] == Decimal(exact_mass) and projected[mass_target]["units"] == "g"
    assert "amount" not in projected[pending] and "units" not in projected[pending]
    assert postgres("""
        SELECT NOT has_table_privilege(current_user, 'seedbank_lot_movements', 'UPDATE')
           AND NOT has_table_privilege(current_user, 'seedbank_lot_movements', 'DELETE')
           AND (SELECT relrowsecurity AND relforcerowsecurity FROM pg_class
                WHERE oid='seedbank_lot_movements'::regclass)
           AND NOT EXISTS (SELECT FROM seedbank_lot_movements);
    """, runtime=True) == "t"
    assert postgres(f"""
        BEGIN;
        SET LOCAL app.current_tenant='{tenant}';
        SELECT count(*) FROM seedbank_lot_movements WHERE kind='lot_transfer';
        SET LOCAL app.current_tenant='{other_tenant}';
        SELECT count(*) FROM seedbank_lot_movements;
        ROLLBACK;
    """, runtime=True) == "2\n0"
    # Reconciliation must span the 50-row page boundary without rounding mass.
    paged = create("Paged mass check")
    open_lot(paged, "1", "g")
    movement_path = f"{LOT_MOVEMENTS}/{paged}/movements"
    for _ in range(50):
        request(movement_path, data=record("receipt", "0.000000001", unit="kg", to_vault_id=vault),
                token=owner, status=201)
    latest = request(movement_path, token=reviewer)
    earlier = request(f"{movement_path}?offset=50", token=reviewer)
    assert latest["next_offset"] == 50 and len(earlier["movements"]) == 1
    assert latest["total"] == earlier["total"] == "1.00005"
    assert latest["reconciliation"] == earlier["reconciliation"] == {
        "movement_count": 51, "opening": "1", "received": "0.00005", "issued": "0",
        "correction_in": "0", "correction_out": "0", "transfer_in": "0",
        "transfer_out": "0", "relocated": "0",
    }
    state = credentials | {"source": source, "destination": destination, "transfer": first,
                           "payload": payload, "vault": vault, "reviewer": reviewer_email,
                           "reviewerPassword": lot["reviewerPassword"]}
    state["vault_registration"] = vault_registration
    state["registration"] = registration
    state["tenant"] = str(tenant)
    state["stockReads"] = verify_stock_reads(
        tenant, other_tenant, source, destination, first["id"], reviewer, outsider, reviewer_email,
    )
    verify_transfer(state, restored=False)
    batch_source = create("BrAPI batch source")
    batch_destination = create("BrAPI batch destination")
    destination_vault = request("/api/v2/seed-bank/vaults", token=owner,
                                data={"name": "BrAPI destination vault"})["id"]
    open_lot(batch_source, "10")
    open_lot(batch_destination, "0")
    batch = [
        {"fromSeedLotDbId": batch_source, "toSeedLotDbId": batch_destination,
         "units": "seed", "amount": amount, "transactionDescription": f"Synthetic batch transfer {index}",
         "additionalInfo": {"fromVaultDbId": vault, "toVaultDbId": destination_vault}}
        for index, amount in enumerate((4, 3), start=1)
    ]
    schema = SPEC["paths"]["/seedlots/transactions"]["post"]["requestBody"]["content"]["application/json"]["schema"]
    validate_schema(schema, batch)
    key = str(uuid4())
    request(TRANSACTIONS, data=batch, status=401)
    request(TRANSACTIONS, token=unassigned, data=batch, idempotency_key=key, status=403)
    request(TRANSACTIONS, token=reviewer, data=batch, idempotency_key=key, status=403)
    request(TRANSACTIONS, token=outsider, data=batch, idempotency_key=key, status=404)
    request(TRANSACTIONS, token=owner, data=batch, status=400)
    request(TRANSACTIONS, token=owner, data=batch, idempotency_key="invalid", status=400)
    request(TRANSACTIONS, token=owner, data=[], idempotency_key=key, status=400)
    request(TRANSACTIONS, token=owner, data=batch * 13, idempotency_key=key, status=400)
    request(TRANSACTIONS, token=owner, data=[batch[0] | {"toSeedLotDbId": None}],
            idempotency_key=key, status=400)
    request(TRANSACTIONS, token=owner, data=[batch[0] | {"additionalInfo": {"fromVaultDbId": vault}}],
            idempotency_key=key, status=400)
    request(TRANSACTIONS, token=owner, data=[batch[0] | {"amount": 0.5}], idempotency_key=key, status=400)
    request(TRANSACTIONS, token=owner,
            data=[batch[0] | {"additionalInfo": {"fromVaultDbId": vault, "toVaultDbId": other_vault}}],
            idempotency_key=key, status=404)
    request(TRANSACTIONS, token=owner, data=[batch[0], batch[1] | {"amount": 7}],
            idempotency_key=key, status=409)
    assert request(f"{LOT_MOVEMENTS}/{batch_source}/movements", token=owner)["total"] == "10"
    assert request(f"{LOT_MOVEMENTS}/{batch_destination}/movements", token=owner)["total"] == "0"
    assert request(f"{TRANSACTIONS}?seedLotDbId={batch_source}", token=owner)["result"]["data"] == []
    with ThreadPoolExecutor(max_workers=2) as workers:
        saved, replay = workers.map(
            lambda _: request(TRANSACTIONS, token=owner, data=batch, idempotency_key=key), range(2),
        )
    assert saved == replay
    validate("/seedlots/transactions", saved, "post")
    projected = saved["result"]["data"]
    assert [row["amount"] for row in projected] == [4, 3]
    assert len({row["transactionDbId"] for row in projected}) == 2
    for lot_id, balance, position in ((batch_source, "3", vault), (batch_destination, "7", destination_vault)):
        ledger = request(f"{LOT_MOVEMENTS}/{lot_id}/movements", token=reviewer)
        assert ledger["total"] == balance
        assert next(row for row in ledger["balances"] if row["vault_id"] == position)["quantity"] == balance
        by_id = {row["id"]: row for row in ledger["movements"] if row["kind"] == "lot_transfer"}
        assert set(by_id) == {row["transactionDbId"] for row in projected}
        for index, (result, submitted) in enumerate(zip(projected, batch, strict=True)):
            entry = by_id[result["transactionDbId"]]
            assert entry["actor"]["subject"] and entry["reason"] == submitted["transactionDescription"]
            assert entry["brapi_batch_id"] == key and entry["brapi_batch_index"] == index
            assert entry["from_vault_id"] == vault and entry["to_vault_id"] == destination_vault
            query = f"{TRANSACTIONS}?transactionDbId={entry['id']}"
            assert request(query, token=owner)["result"]["data"] == [result]
    for changed in (batch[:1], batch[::-1], [batch[0], batch[1] | {"transactionDescription": "Changed reason"}]):
        request(TRANSACTIONS, token=owner, data=changed, idempotency_key=key, status=409)
    assert request(TRANSACTIONS, token=owner, data=[batch[0] | {"amount": 4.0}, batch[1]],
                   idempotency_key=key) == saved
    postgres(f"""
        INSERT INTO membership_permissions (membership_id, permission)
        SELECT m.id, 'seedbank:movement:write' FROM memberships m
        JOIN users u ON u.id = m.user_id WHERE u.email = '{reviewer_email}';
    """)
    reviewer_as_writer = request("/api/auth/login", form={
        "username": reviewer_email, "password": lot["reviewerPassword"],
    })["access_token"]
    request(TRANSACTIONS, token=reviewer_as_writer, data=batch, idempotency_key=key, status=409)
    exact_write = [batch[0] | {"fromSeedLotDbId": mass_target, "toSeedLotDbId": mass,
                               "additionalInfo": {"fromVaultDbId": vault, "toVaultDbId": vault},
                               "units": "g", "amount": "EXACT_AMOUNT"}]
    encoded = json.dumps(exact_write).replace('"EXACT_AMOUNT"', exact_mass)
    precise = request(TRANSACTIONS, token=owner, raw_json=encoded,
                      idempotency_key=str(uuid4()), parse_float=Decimal)
    assert precise["result"]["data"][0]["amount"] == Decimal(exact_mass)
    assert request(f"{LOT_MOVEMENTS}/{mass}/movements", token=owner)["total"] == exact_mass
    smallest = [exact_write[0] | {"fromSeedLotDbId": mass, "toSeedLotDbId": mass_target}]
    precise = request(TRANSACTIONS, token=owner, raw_json=json.dumps(smallest).replace('"EXACT_AMOUNT"', "1e-6"),
                      idempotency_key=str(uuid4()), parse_float=Decimal)
    assert precise["result"]["data"][0]["amount"] == Decimal("0.000001")
    state["batch"] = {"source": batch_source, "destination": batch_destination,
                      "key": key, "payload": batch, "response": saved}
    if "BRAPI_JS_BUNDLE" in os.environ:
        state["brapijs"] = []
        # The two large masses round to the same JS Number. Keep the independent
        # expected balances and the gram inputs as exact decimal text until transport.
        for unit, opening, amounts, balances in (
            ("seed", "10", [4, 3], ["3", "7"]),
            ("g", exact_mass, ["9223372036854.775805", "0.000001"], ["0.000001", "9223372036854.775806"]),
        ):
            source_js = create(f"BrAPI.js source {unit}")
            destination_js = create(f"BrAPI.js destination {unit}")
            open_lot(source_js, opening, unit)
            open_lot(destination_js, "0", unit)
            client_batch = {
                "key": str(uuid4()), "balances": balances,
                "payload": [row | {"fromSeedLotDbId": source_js, "toSeedLotDbId": destination_js,
                                   "amount": amount, "units": unit}
                            for row, amount in zip(batch, amounts, strict=True)],
            }
            state["brapijs"].append(client_batch)
            verify_brapijs_batch(state, owner, reviewer, client_batch)
    print("Verified BrAPI batch atomicity, exact write quantities, attribution, concurrent replay and tenant isolation.")
    state_path.write_text(json.dumps(state))
    print("Verified authorized lot transfers, exact decimal projection, retry, and cross-organization denial.")


if __name__ == "__main__":
    if os.environ.get("BRAPI_REFERENCE_RESTORE_CHECK") == "1":
        verify_restored_research_lot(json.loads(Path(os.environ["BRAPI_REFERENCE_BROWSER_STATE"]).read_text())["seedLot"])
    elif exchange := os.environ.get("BRAPI_SEED_LOT_EXCHANGE_STATE"):
        state_path = Path(exchange)
        if os.environ.get("BRAPI_SEED_LOT_READ_ONLY_CHECK") == "1":
            verify_read_only_transactions(json.loads(state_path.read_text()))
        elif state_path.exists():
            verify_transfer(json.loads(state_path.read_text()), restored=True)
        else:
            seed_lot_exchange(state_path)
    else:
        main()
