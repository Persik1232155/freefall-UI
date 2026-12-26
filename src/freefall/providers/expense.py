from __future__ import annotations

import contextvars
import json
import math
import os
import re
from decimal import Decimal, InvalidOperation, ROUND_HALF_UP
from urllib.parse import urlsplit

LIMIT = 100_000_000_000_000
_SCOPE = contextvars.ContextVar("freefall_expense_scope", default=None)
_meter = None


def nanos(value):
    if type(value) not in (int, float) or not 0 <= value <= LIMIT / 1e9 or not math.isfinite(value):
        return None
    try:
        rounded = int((Decimal(str(value)) * 1_000_000_000).to_integral_value(rounding=ROUND_HALF_UP))
        return max(1, rounded) if value > 0 else rounded
    except (InvalidOperation, ValueError, OverflowError):
        return None


def count(value):
    return value if type(value) is int and 0 <= value <= 100_000_000 else None


class Meter:
    def __init__(self, emit):
        self.emit = emit
        self.seq = self.reported = self.estimated = self.unknown = self.pending = 0
        self.reported_nano = self.estimated_nano = 0

    def snapshot(self):
        return dict(seq=self.seq, reported=self.reported, estimated=self.estimated, unknown=self.unknown,
                    pending=self.pending, reportedNano=self.reported_nano, estimatedNano=self.estimated_nano)

    def publish(self):
        self.seq += 1
        try:
            self.emit(self.snapshot())
        except Exception:
            pass

    def begin(self):
        self.pending += 1
        self.publish()
        return Ticket(self)


class Ticket:
    def __init__(self, meter):
        self.meter = meter
        self.closed = False

    def end(self, classification=None):
        if self.closed:
            return
        self.closed = True
        m = self.meter
        m.pending -= 1
        if classification is not None and (type(classification) is not tuple or len(classification) != 2):
            classification = None
        if classification is not None:
            kind, amount = classification
            if type(amount) is not int or not 0 <= amount <= LIMIT or kind not in ("reported", "estimated"):
                classification = None
            elif getattr(m, kind + "_nano") + amount > LIMIT:
                classification = None
            else:
                setattr(m, kind + "_nano", getattr(m, kind + "_nano") + amount)
                setattr(m, kind, getattr(m, kind) + 1)
        if classification is None:
            m.unknown += 1
        m.publish()


def meter():
    global _meter
    nonce = os.environ.get("FREEFALL_COST_NONCE", "")
    if _meter is None and re.fullmatch(r"[a-f0-9]{64}", nonce):
        def emit(snapshot):
            print("FREEFALL_COST_V1 " + nonce + " " + json.dumps(snapshot, separators=(",", ":")), flush=True)
        _meter = Meter(emit)
    return _meter


def begin():
    m = meter()
    if m is None:
        return None
    scope = _SCOPE.get()
    if scope is not None:
        scope[0] += 1
    return m.begin()


def official(url, host, path):
    try:
        u = urlsplit(url)
        return u.scheme == "https" and u.hostname == host and u.port in (None, 443) and not u.username and not u.password and not u.query and not u.fragment and u.path == path
    except (ValueError, AttributeError):
        return False


def sse_cost_receipt(url, event, model_spec="", owned_service_url=""):
    usage = event.get("usage")
    if not isinstance(usage, dict):
        return False, None
    choices = event.get("choices")
    if isinstance(choices, list) and all(isinstance(c, dict) and c.get("finish_reason") is not None for c in choices) and official(url, "openrouter.ai", "/api/v1/chat/completions"):
        if "cost" not in usage and usage.get("is_byok") is not True:
            return False, None
        value = nanos(usage.get("cost"))
        return True, ("reported", value) if value is not None and (usage.get("is_byok") is None or usage.get("is_byok") is False) else None
    if owned_service_url and url == owned_service_url.rstrip("/") + "/chat/completions" and model_spec.startswith("openai-compatible:"):
        try:
            u = urlsplit(url)
            local = u.scheme == "http" and u.hostname == "127.0.0.1" and u.port and u.path == "/v1/chat/completions" and not u.username and not u.password and not u.query and not u.fragment
        except ValueError:
            local = False
        if local and "freefall_opencode_estimate_usd" in usage:
            value = nanos(usage.get("freefall_opencode_estimate_usd"))
            return True, ("estimated", value) if value is not None and value > 0 and count(usage.get("total_tokens")) not in (None, 0) else None
    return False, None


def sse_cost(url, event, model_spec="", owned_service_url=""):
    return sse_cost_receipt(url, event, model_spec, owned_service_url)[1]

def openai_estimate(url, response, request):
    if not official(url, "api.openai.com", "/v1/responses") or not isinstance(response, dict) or request.get("tools"):
        return None
    prices = {"gpt-4.1-mini-2025-04-14": (400, 100, 1600), "gpt-5.4-mini-2026-03-17": (750, 75, 4500)}
    rates = prices.get(response.get("model")) if isinstance(response.get("model"), str) else None
    if rates is None or response.get("service_tier") not in ("default", "standard"):
        return None
    usage = response.get("usage")
    if not isinstance(usage, dict):
        return None
    details = usage.get("input_tokens_details")
    if not isinstance(details, dict) or details.get("cache_write_tokens") not in (None, 0) or details.get("cache_write_tokens_details"):
        return None
    total, output, cached = count(usage.get("input_tokens")), count(usage.get("output_tokens")), count(details.get("cached_tokens"))
    if None in (total, output, cached) or total + output == 0 or cached > total:
        return None
    return "estimated", (total - cached) * rates[0] + cached * rates[1] + output * rates[2]


class AccountedStream:
    def __init__(self, stream, account):
        self.stream = stream
        self.scope = [0]
        self.account = account
        self.closed = False

    def __aiter__(self):
        return self

    def finish(self):
        if not self.closed:
            self.closed = True
            if self.scope[0] == 0 and self.account:
                m = meter()
                if m is not None:
                    m.begin().end()

    async def __anext__(self):
        token = _SCOPE.set(self.scope)
        try:
            return await anext(self.stream)
        except BaseException:
            self.finish()
            raise
        finally:
            _SCOPE.reset(token)

    async def aclose(self):
        token = _SCOPE.set(self.scope)
        try:
            close = getattr(self.stream, "aclose", None)
            if close:
                await close()
        finally:
            self.finish()
            _SCOPE.reset(token)


def accounted_stream(provider, *args, **kwargs):
    stream = provider.stream(*args, **kwargs)
    if meter() is None:
        return stream
    return AccountedStream(stream, not str(getattr(provider, "name", "")).startswith("fake:"))


class AccountedDecider:
    def __init__(self, inner):
        self.inner = inner

    def __getattr__(self, name):
        return getattr(self.inner, name)

    async def decide(self, questions, **kwargs):
        scope = [0]
        token = _SCOPE.set(scope)
        try:
            return await self.inner.decide(questions, **kwargs)
        finally:
            if questions and scope[0] == 0:
                m = meter()
                if m is not None:
                    m.begin().end()
            _SCOPE.reset(token)


def accounted_decider(inner, spec):
    return inner if meter() is None or spec.partition(":")[0] in ("local", "heuristic", "none", "fake") else AccountedDecider(inner)
