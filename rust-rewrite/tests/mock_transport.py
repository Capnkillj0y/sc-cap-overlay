"""Cross-language integration check. Only binds the local test environment."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
import grpc
from telemetry import Frame

def stream(request, context):
    if dict(context.invocation_metadata()).get("authorization") != "Bearer mock-test-only":
        context.abort(grpc.StatusCode.UNAUTHENTICATED, "test rejection")
    assert request == b""
    f = Frame()
    state = f.vehicle.state
    state.class_name = "GLSN_Shiv"
    state.power.powerplants = True
    state.annunciators.misl = 1
    flare = f.weapons.countermeasures.add(type=1, amount=8)
    noise = f.weapons.countermeasures.add(type=2, amount=3)
    yield f.SerializeToString()
    flare.amount, noise.amount = 5, 0
    state.annunciators.misl = 5
    yield f.SerializeToString()

if __name__ == "__main__":
    server = grpc.server(ThreadPoolExecutor(max_workers=2), options=[("grpc.so_reuseport", 0)])
    service = grpc.method_handlers_generic_handler("sc.game.telemetry.v1.GameTelemetryService", {
        "TelemetryStream": grpc.unary_stream_rpc_method_handler(stream),
    })
    server.add_generic_rpc_handlers((service,))
    if server.add_insecure_port("127.0.0.1:2942") != 2942:
        raise RuntimeError("Local test port is occupied")
    server.start()
    try:
        subprocess.run([os.environ.get("CARGO", "cargo"), "run", "--locked", "--example", "mock_probe"],
                       cwd=ROOT / "rust-rewrite", check=True, timeout=120)
        subprocess.run([os.environ.get("CARGO", "cargo"), "run", "--locked", "--example", "driver_probe"],
                       cwd=ROOT / "rust-rewrite", check=True, timeout=120)
    finally:
        server.stop(0).wait()
