"""web.search.site, methods `stackexchange-key` and `stackexchange`: the Stack Exchange API.

API (https://api.stackexchange.com/docs/advanced-search): GET
https://api.stackexchange.com/2.3/search/advanced?q=...&site=stackoverflow&order=desc&sort=relevance
&pagesize=N&filter=withbody[&key=...]. Answers are always compressed (gzip); `items[]` have `title`
(HTML-escaped), `link`, `score`, `is_answered`, `answer_count`, `tags`, `body`; `quota_remaining`
is the day's quota left. No key is needed (300 requests a day per IP); the optional `stackexchange`
connection's `key` raises that to 10,000. Only Stack Exchange sites are answered here; any other
site answers `retry: "next"` so a general search with a site filter runs instead.
Standard library only.
"""

from __future__ import annotations

import urllib.parse
from typing import Any

import hirfa_io
import webio
from hirfa_io import Fail

DEFAULT_URL = "https://api.stackexchange.com/2.3"


def se_site(site: str) -> str | None:
    """The API's site parameter for a Stack Exchange site, or None for other sites."""
    domain = webio.site_domain(site) or ""
    for short in webio.SE_SITES:
        if domain in (f"{short}.com", f"{short}.net", f"www.{short}.com"):
            return short
    if domain.endswith(".stackexchange.com") and domain.count(".") == 2:
        return domain.split(".")[0]
    return None


def handle(ctx: hirfa_io.Context) -> dict[str, Any]:
    query = str(ctx.input.get("query", "")).strip()
    if not query:
        raise Fail("query must not be empty")
    site = se_site(str(ctx.input.get("site") or "stackoverflow"))
    if site is None:
        raise Fail(f"{ctx.input.get('site')} is not a Stack Exchange site; use a general search with a site filter", "next")
    count = min(max(int(ctx.input.get("count") or 10), 1), 30)
    params = {"q": query, "site": site, "order": "desc", "sort": "relevance", "pagesize": count, "filter": "withbody"}
    if ctx.connection.get("key"):
        params["key"] = str(ctx.connection["key"])
    base = str(ctx.connection.get("url") or DEFAULT_URL).rstrip("/")
    try:
        answer = webio.get_json(f"{base}/search/advanced?" + urllib.parse.urlencode(params), timeout=20)
    except webio.HttpError as exc:
        if exc.status == 400 and "throttle" in exc.body.lower():
            raise Fail("Stack Exchange throttled the request; try later", "next") from None
        raise webio.service_fail(exc, "Stack Exchange") from None
    except Exception as exc:
        raise webio.service_fail(exc, "Stack Exchange") from None
    if not isinstance(answer, dict):
        raise Fail("Stack Exchange's answer is not an object", "next")
    if answer.get("error_id"):
        raise Fail(f"Stack Exchange: {answer.get('error_name')}: {answer.get('error_message')}", "next")
    results = []
    for item in answer.get("items") or []:
        if not isinstance(item, dict) or not item.get("link"):
            continue
        state = "accepted answer" if item.get("accepted_answer_id") else (
            f"{item.get('answer_count', 0)} answers" if item.get("is_answered") else "unanswered")
        results.append({
            "title": webio.strip_tags(str(item.get("title") or "")),
            "url": str(item["link"]),
            "snippet": f"[score {item.get('score', 0)}, {state}; tags: {', '.join(item.get('tags') or [])}] "
                       + webio.strip_tags(str(item.get("body") or ""))[:300],
            "score": item.get("score"),
            "is_answered": item.get("is_answered"),
            "answer_count": item.get("answer_count"),
            "tags": item.get("tags") or [],
        })
    data = {"query": query, "site": site, "results": results, "source": "stackexchange",
            "quota_remaining": answer.get("quota_remaining")}
    return ctx.success(webio.format_results(results, f"{query} (site {site})", "Stack Exchange"), data=data, done=True)


if __name__ == "__main__":
    hirfa_io.main(handle)
