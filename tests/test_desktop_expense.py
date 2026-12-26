import os
import unittest
from unittest.mock import patch

from freefall.providers import expense
from freefall.providers import _http


class ExpenseTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.snapshots = []
        self.m = expense.Meter(self.snapshots.append)
        self.guard = patch.object(expense, "_meter", self.m)
        self.guard.start()

    def tearDown(self):
        self.guard.stop()

    async def test_reported_request_once_and_retry_unknown(self):
        async def repeated(*args, **kwargs):
            yield {"choices": [], "usage": {"cost": .0012, "cost_details": {"upstream_inference_cost": 10}}}
            yield {"choices": [], "usage": {"cost": .0012}}
        with patch.object(_http, "_sse_json", repeated):
            for _ in range(2):
                result = [e async for e in _http.sse_json("https://openrouter.ai/api/v1/chat/completions", headers={}, payload={})]
                self.assertEqual(len(result), 2)
        self.assertEqual(self.m.reported, 2)
        self.assertEqual(self.m.reported_nano, 2_400_000)
        async def refused(*args, **kwargs):
            if False:
                yield {}
            raise RuntimeError("synthetic transport failure")
        with patch.object(_http, "_sse_json", refused):
            with self.assertRaises(RuntimeError):
                _ = [e async for e in _http.sse_json("https://openrouter.ai/api/v1/chat/completions", headers={}, payload={})]
        self.assertEqual(self.m.unknown, 1)
        self.assertEqual(self.m.pending, 0)
        self.assertEqual(self.m.reported_nano, 2_400_000)

    async def test_cancelled_without_usage_is_not_free(self):
        async def stream(*args, **kwargs):
            yield {"choices": [{"delta": {"content": "synthetic"}}]}
            yield {"choices": [], "usage": {"cost": .01}}
        with patch.object(_http, "_sse_json", stream):
            s = _http.sse_json("https://openrouter.ai/api/v1/chat/completions", headers={}, payload={})
            await anext(s)
            self.assertEqual(self.m.pending, 1)
            await s.aclose()
        self.assertEqual(self.m.unknown, 1)
        self.assertEqual(self.m.reported, 0)
        self.assertEqual(self.m.pending, 0)

    async def test_model_scope_counts_underlying_call_not_wrapper_twice(self):
        async def raw(*args, **kwargs):
            yield {"choices": [], "usage": {"cost": 0}}
        class Provider:
            name = "openrouter:synthetic"
            async def stream(self):
                async for _ in _http.sse_json("https://openrouter.ai/api/v1/chat/completions", headers={}, payload={}):
                    yield "text"
        with patch.object(_http, "_sse_json", raw):
            result = [x async for x in expense.accounted_stream(Provider())]
        self.assertEqual(result, ["text"])
        self.assertEqual((self.m.reported, self.m.reported_nano, self.m.unknown), (1, 0, 0))

    def test_strict_cost_fields_endpoint_and_ownership(self):
        event = {"choices": [], "usage": {"cost": 0.02}}
        self.assertEqual(expense.sse_cost("https://openrouter.ai/api/v1/chat/completions", event), ("reported", 20_000_000))
        for url in ("https://openrouter.ai.evil.invalid/api/v1/chat/completions", "https://openrouter.ai/v1/chat/completions", "http://openrouter.ai/api/v1/chat/completions"):
            self.assertIsNone(expense.sse_cost(url, event))
        for value in (True, float("nan"), -1, 10**400, "1.2", float("inf")):
            self.assertIsNone(expense.nanos(value))
        local="http://127.0.0.1:1234/v1"
        ev={"usage":{"freefall_opencode_estimate_usd":.003,"total_tokens":25}}
        self.assertEqual(expense.sse_cost(local+"/chat/completions",ev,"openai-compatible:model",local),("estimated",3_000_000))
        self.assertIsNone(expense.sse_cost(local+"/chat/completions",ev,"openai-compatible:model","http://127.0.0.1:1235/v1"))
        self.assertIsNone(expense.sse_cost(local+"/chat/completions",ev,"openai-compatible:model"))
        ev["usage"]["freefall_opencode_estimate_usd"]=0
        self.assertIsNone(expense.sse_cost(local+"/chat/completions",ev,"openai-compatible:model",local))

    def test_direct_openai_snapshot_cached_and_tier(self):
        url = "https://api.openai.com/v1/responses"
        response = dict(model="gpt-5.4-mini-2026-03-17", service_tier="default",usage=dict(input_tokens=1000,output_tokens=200,input_tokens_details={"cached_tokens":400},output_tokens_details={"reasoning_tokens":100}))
        self.assertEqual(expense.openai_estimate(url,response,{}),("estimated",1_380_000))
        for update in ({"service_tier":"priority"},{"model":"other"}):
            self.assertIsNone(expense.openai_estimate(url,response|update,{}))
        self.assertIsNone(expense.openai_estimate("https://custom.invalid/v1/responses",response,{}))
        self.assertIsNone(expense.openai_estimate(url,response,{"tools":[{}]}))
        response["usage"]["input_tokens_details"]={}
        self.assertIsNone(expense.openai_estimate(url,response,{}))

    async def test_unreported_direct_provider_and_remote_decider_unknown(self):
        class Provider:
            name = "chatgpt:fixture"
            async def stream(self):
                yield "a"
        class Decider:
            async def decide(self, questions, **kwargs):
                return []
        self.assertEqual([x async for x in expense.accounted_stream(Provider())], ["a"])
        await expense.accounted_decider(Decider(),"openai:fixture").decide([object()])
        await expense.accounted_decider(Decider(),"local").decide([object()])
        self.assertEqual(self.m.unknown,2)
        self.assertEqual(self.m.pending,0)

    def test_idempotent_ticket(self):
        ticket=self.m.begin()
        ticket.end(("reported",1000))
        ticket.end(("reported",1000))
        self.assertEqual(self.m.reported,1)
        self.assertEqual(self.m.reported_nano,1000)
        self.assertEqual(self.m.seq,2)


    async def test_conflicting_or_invalid_terminal_receipts_unknown(self):
        url = "https://openrouter.ai/api/v1/chat/completions"
        async def sample(events):
            for event in events:
                yield event
        good = {"choices": [], "usage": {"cost": .0012}}
        for second in ({"choices": [], "usage": {"cost": .002}},
                       {"choices": [], "usage": {"cost": "invalid"}},
                       {"choices": [], "usage": {"is_byok": True, "cost": .0012}}):
            async def conflicting(*args, **kwargs):
                async for event in sample([good, second, good]):
                    yield event
            with patch.object(_http, "_sse_json", conflicting):
                _ = [e async for e in _http.sse_json(url, headers={}, payload={})]
        self.assertEqual((self.m.reported, self.m.unknown, self.m.reported_nano), (0, 3, 0))

    async def test_opencode_early_terminal_duplicates_and_conflict(self):
        local = "http://127.0.0.1:1234/v1"
        url = local + "/chat/completions"
        event = {"usage": {"freefall_opencode_estimate_usd": .003, "total_tokens": 25}}
        async def identical(*args, **kwargs):
            yield event
            yield {"choices": [{"delta": {"content": "synthetic"}}]}
            yield event
        async def conflict(*args, **kwargs):
            yield event
            yield {"usage": {"freefall_opencode_estimate_usd": .004, "total_tokens": 25}}
        with patch.object(_http.os, "environ", {"FREEFALL_COST_OPENCODE_SERVICE_URL": local}):
            for fn in (identical, conflict):
                with patch.object(_http, "_sse_json", fn):
                    _ = [e async for e in _http.sse_json(url, headers={}, payload={}, model_spec="openai-compatible:synthetic")]
        self.assertEqual((self.m.estimated, self.m.estimated_nano, self.m.unknown), (1, 3_000_000, 1))

    async def test_openai_response_streams_have_isolated_receipts(self):
        import asyncio
        from freefall.providers.openai_responses import OpenAIResponses
        provider = OpenAIResponses("synthetic")
        first = asyncio.Event()
        second = asyncio.Event()
        async def fake_stream(messages, *, images, tools, max_tokens, expense_result=None):
            value = ("estimated", messages[0])
            if expense_result is None:
                provider.expense_result = value
            else:
                expense_result[0] = value
            if messages[0] == 100:
                first.set()
                await second.wait()
            else:
                await first.wait()
                second.set()
            yield "synthetic"
        async def collect(amount):
            return [x async for x in provider.stream([amount])]
        with patch.object(provider, "_stream", fake_stream, create=True):
            await asyncio.gather(collect(100), collect(200))
        self.assertEqual((self.m.estimated, self.m.estimated_nano), (2, 300))

    def test_byok_and_malformed_ticket_unknown(self):
        url = "https://openrouter.ai/api/v1/chat/completions"
        self.assertIsNone(expense.sse_cost(url, {"choices": [], "usage": {"cost": .01, "is_byok": True}}))
        self.assertIsNone(expense.sse_cost(url, {"choices": [], "usage": {"cost": 0, "is_byok": "false"}}))
        self.assertEqual(expense.sse_cost(url, {"choices": [], "usage": {"cost": 0, "is_byok": False}}), ("reported", 0))
        self.m.begin().end(("reported", expense.LIMIT))
        self.m.begin().end(("reported", 1))
        self.m.begin().end("bad")
        self.assertEqual((self.m.reported, self.m.reported_nano, self.m.unknown, self.m.pending), (1, expense.LIMIT, 2, 0))


if __name__ == "__main__":
    unittest.main()
