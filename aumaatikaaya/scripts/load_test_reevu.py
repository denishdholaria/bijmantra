#!/usr/bin/env python3
import asyncio
import os
import time
import urllib.request

BASE_URL = os.getenv("AUM_BASE_URL", "http://127.0.0.1:8080")
TOKEN = os.getenv("AUM_TOKEN", "")
REQUESTS = int(os.getenv("AUM_LOAD_REQUESTS", "50"))
CONCURRENCY = int(os.getenv("AUM_LOAD_CONCURRENCY", "10"))

async def one(session):
    loop = asyncio.get_event_loop()
    def call():
        req = urllib.request.Request(f"{BASE_URL}/api/v2/reevu/diagnostics", headers={"Authorization": f"Bearer {TOKEN}"})
        with urllib.request.urlopen(req, timeout=10) as response:
            return response.status
    return await loop.run_in_executor(None, call)

async def main():
    semaphore = asyncio.Semaphore(CONCURRENCY)
    async def bounded():
        async with semaphore:
            return await one(None)
    start = time.monotonic()
    results = await asyncio.gather(*[bounded() for _ in range(REQUESTS)], return_exceptions=True)
    elapsed = time.monotonic() - start
    failures = [r for r in results if not isinstance(r, int) or r >= 400]
    print(f"requests={REQUESTS} concurrency={CONCURRENCY} elapsed={elapsed:.2f}s failures={len(failures)}")

if __name__ == "__main__":
    asyncio.run(main())