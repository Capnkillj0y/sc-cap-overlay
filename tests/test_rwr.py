import unittest
from concurrent.futures import ThreadPoolExecutor
import grpc
from telemetry import Stream, Frame, STATES, action, decode
from rwr_audio import tone, brand


class TestRWR(unittest.TestCase):
    def test_states(self):
        for i, name in enumerate(STATES):
            frame = Frame()
            frame.vehicle.state.class_name = "ANVL_Lightning_F8C"
            frame.vehicle.state.annunciators.misl = i
            reading = decode(frame.SerializeToString())
            self.assertEqual(reading[2], name)
            expected = "Silent" if i < 3 else "Lock" if i < 5 else "Inbound"
            self.assertEqual(action(reading, "Lock", "Inbound"), expected)
        self.assertEqual(action(decode(b""), "Lock", "Inbound"), "Silent")
        self.assertEqual(action(("x", "", "unknown"), "Lock", "Inbound"), "Silent")

    def test_voices_and_loops(self):
        self.assertEqual(brand("ANVL_Lightning_F8C", ""), "Anvil")
        self.assertEqual(brand("", "Aegis Dynamics"), "Aegis")
        self.assertEqual(brand("DRAK_Cutlass", ""), "Default")
        self.assertEqual(len(tone(False)), 96000)
        self.assertEqual(len(tone(True)), 32000)

    def test_loopback(self):
        def send(req, ctx):
            if dict(ctx.invocation_metadata()).get("authorization") != "Bearer test":
                ctx.abort(grpc.StatusCode.UNAUTHENTICATED, "")
            # Hand-coded SDK wire bytes: vehicle/state/class_name + panel/misl.
            for code in (1, 1, 3, 5, 1):
                yield bytes.fromhex("1a 09 12 07 12 01 58 3a 02 50") + bytes([code])
            yield b""

        server = grpc.server(ThreadPoolExecutor(2))
        handler = grpc.unary_stream_rpc_method_handler(send)
        server.add_generic_rpc_handlers(
            (
                grpc.method_handlers_generic_handler(
                    "sc.game.telemetry.v1.GameTelemetryService",
                    {"TelemetryStream": handler},
                ),
            )
        )
        port = server.add_insecure_port("127.0.0.1:0")
        server.start()
        client = Stream("test", f"127.0.0.1:{port}")
        try:
            self.assertEqual(
                [client.events.get(timeout=3)[2][2] for _ in range(5)],
                [
                    "nominal",
                    "minor_flashing",
                    "major_flashing",
                    "nominal",
                    "unspecified",
                ],
            )
        finally:
            client.close()
            server.stop(0).wait()
