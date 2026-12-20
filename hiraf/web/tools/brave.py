"""web.search and web.search.site, method `brave`: the Brave Search API's web search.

API (https://api-dashboard.search.brave.com/app/documentation/web-search/get-started):
GET https://api.search.brave.com/res/v1/web/search?q=...&count=N (count at most 20), header
`X-Subscription-Token: <key>`. Results: `web.results[]` with `title`, `url`, `description` and
optional `extra_snippets`. A `site` in the input becomes a `site:` filter in the query.
Connection `brave-search`: `key` (secret), optional `url` to point at another endpoint.
Standard library only. The key goes only into the request header and is never printed.
"""

from __future__ import annotations

import urllib.parse
from typing import Any

import hirfa_io
import webio
from hirfa_io import Fail

DEFAULT_URL = "https://api.search.brave.com/res/v1/web/search"


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    query = str(ctx.input.get("query", "")).strip()
    if not query:
        raise Fail("query must not be empty")
    key = str(ctx.connection.get("key") or "")
    if not key:
        raise Fail("the brave-search connection has no key: nasaq connect add brave-search", "next")
    count = min(max(int(ctx.input.get("count") or 10), 1), 20)
    site = webio.site_domain(ctx.input.get("site"))
    full_query = f"site:{site} {query}" if site else query
    endpoint = str(ctx.connection.get("url") or DEFAULT_URL)
    url = endpoint + ("&" if "?" in endpoint else "?") + urllib.parse.urlencode({"q": full_query, "count": count})
    try:
        answer = webio.get_json(url, {"X-Subscription-Token": key}, timeout=20)
    except Exception as exc:
        raise webio.service_fail(exc, "Brave Search") from None
    web = answer.get("web") if isinstance(answer, dict) else None
    items = web.get("results") if isinstance(web, dict) else []
    results = []
    for item in items if isinstance(items, list) else []:
        if not isinstance(item, dict) or not item.get("url"):
            continue
        snippet = webio.strip_tags(str(item.get("description") or ""))
        extra = [webio.strip_tags(str(s)) for s in item.get("extra_snippets") or []][:2]
        results.append({"title": webio.strip_tags(str(item.get("title") or item["url"])), "url": str(item["url"]),
                        "snippet": " ... ".join([snippet] + extra).strip(" .")[:500]})
        if len(results) >= count:
            break
    return ctx.success(webio.format_results(results, full_query, "Brave Search"),
                       data={"query": full_query, "results": results, "source": "brave"}, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
