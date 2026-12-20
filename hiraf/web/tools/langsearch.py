"""web.search and web.search.site, method `langsearch`: the LangSearch Web Search API.

API (https://docs.langsearch.com/api/web-search-api): POST https://api.langsearch.com/v1/web-search
with `Authorization: Bearer <key>` and JSON `{query, count (1-50), freshness, includeDomains,
contents}`. Results: `data.webPages.value[]` with `name`, `url`, `snippet` (or `text` in text
mode), `datePublished`. A `site` in the input becomes `includeDomains`, not a query filter.
Connection `langsearch`: `key` (secret), optional `url` to point at another endpoint.
Standard library only. The key goes only into the request header and is never printed.
"""

from __future__ import annotations

from typing import Any

import hirfa_io
import webio
from hirfa_io import Fail

DEFAULT_URL = "https://api.langsearch.com/v1/web-search"


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    query = str(ctx.input.get("query", "")).strip()
    if not query:
        raise Fail("query must not be empty")
    key = str(ctx.connection.get("key") or "")
    if not key:
        raise Fail("the langsearch connection has no key: nasaq connect add langsearch", "next")
    count = min(max(int(ctx.input.get("count") or 10), 1), 50)
    site = webio.site_domain(ctx.input.get("site"))
    body: dict[str, Any] = {"query": query, "count": count, "freshness": "noLimit"}
    if site:
        body["includeDomains"] = [site]
    endpoint = str(ctx.connection.get("url") or DEFAULT_URL)
    try:
        answer = webio.post_json(endpoint, body, {"Authorization": f"Bearer {key}"}, timeout=25)
    except Exception as exc:
        raise webio.service_fail(exc, "LangSearch") from None
    if not isinstance(answer, dict):
        raise Fail("LangSearch answered with something other than a JSON object", "next")
    code = answer.get("code")
    if code not in (None, 200, "200"):
        detail = str(answer.get("msg") or answer.get("message") or "")[:200]
        raise Fail(f"LangSearch answered code {code}: {detail}", "next")
    data = answer.get("data") if isinstance(answer.get("data"), dict) else {}
    pages = data.get("webPages") if isinstance(data.get("webPages"), dict) else {}
    items = pages.get("value") if isinstance(pages.get("value"), list) else []
    results = []
    for item in items:
        if not isinstance(item, dict) or not item.get("url"):
            continue
        snippet = webio.strip_tags(str(item.get("snippet") or item.get("text") or ""))
        result = {"title": webio.strip_tags(str(item.get("name") or item["url"])), "url": str(item["url"]),
                  "snippet": snippet[:500]}
        if item.get("datePublished"):
            result["date"] = str(item["datePublished"])
        results.append(result)
        if len(results) >= count:
            break
    shown = f"site:{site} {query}" if site else query
    return ctx.success(webio.format_results(results, shown, "LangSearch"),
                       data={"query": shown, "results": results, "source": "langsearch"}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
