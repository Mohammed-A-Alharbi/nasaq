"""web.search and web.search.site, method `searxng`: a self-hosted SearXNG instance's JSON API.

API: GET <instance>/search?q=...&format=json&pageno=1 (https://docs.searxng.org/dev/search_api.html).
The instance must allow the JSON format (`search.formats` in settings.yml includes `json`),
otherwise it answers 403. Results: `results[]` with `title`, `url`, `content`. A `site` in the input
becomes a `site:` filter in the query. Connection `searxng`: `url` (default http://localhost:8888).
Standard library only.
"""

from __future__ import annotations

import urllib.parse
from typing import Any

import hirfa_io
import webio
from hirfa_io import Fail

DEFAULT_URL = "http://localhost:8888"


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    query = str(ctx.input.get("query", "")).strip()
    if not query:
        raise Fail("query must not be empty")
    count = min(max(int(ctx.input.get("count") or 10), 1), 20)
    site = webio.site_domain(ctx.input.get("site"))
    full_query = f"site:{site} {query}" if site else query
    base = str(ctx.connection.get("url") or DEFAULT_URL).rstrip("/")
    if urllib.parse.urlsplit(base).scheme not in ("http", "https"):
        raise Fail(f"the searxng connection's url must start with http:// or https://: {base}", "next")
    url = f"{base}/search?" + urllib.parse.urlencode({"q": full_query, "format": "json", "pageno": 1})
    try:
        answer = webio.get_json(url, timeout=20)
    except webio.HttpError as exc:
        if exc.status == 403:
            raise Fail("SearXNG refused JSON (HTTP 403): add `json` to search.formats in its settings.yml", "next") from None
        raise webio.service_fail(exc, "SearXNG") from None
    except Exception as exc:
        raise webio.service_fail(exc, f"SearXNG at {base}") from None
    if not isinstance(answer, dict) or not isinstance(answer.get("results"), list):
        raise Fail("SearXNG's answer has no results list", "next")
    results = []
    for item in answer["results"]:
        if not isinstance(item, dict) or not item.get("url"):
            continue
        results.append({"title": webio.strip_tags(str(item.get("title") or item["url"])), "url": str(item["url"]),
                        "snippet": webio.strip_tags(str(item.get("content") or ""))[:400],
                        "engine": item.get("engine")})
        if len(results) >= count:
            break
    return ctx.success(webio.format_results(results, full_query, "SearXNG"),
                       data={"query": full_query, "results": results, "source": "searxng"}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
