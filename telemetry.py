"""Read-only SC 5.0.4 telemetry. Only decode the fields used by this overlay."""

import math
import threading
import time
from queue import SimpleQueue
import grpc
from google.protobuf import descriptor_pb2, descriptor_pool, message_factory

RPC = "/sc.game.telemetry.v1.GameTelemetryService/TelemetryStream"
STATES = (
    "unspecified",
    "nominal",
    "off",
    "minor_flashing",
    "minor_on",
    "major_flashing",
    "major_on",
)


def frame_type():
    # Local projection of api.proto and types.proto. Unknown fields are skipped.
    file = descriptor_pb2.FileDescriptorProto(name="rwr.proto", syntax="proto3")
    for name, fields in (
        ("FlightState", [("is_landed", 1, "bool"), ("gear", 2, "int")]),
        ("Boost", [("reserves", 3, "float")]),
        ("Instruments", [("boost", 5, "Boost"), ("radar_altitude", 7, "float"), ("vertical_speed_indicator", 8, "float")]),
        ("Flight", [("state", 1, "FlightState"), ("instruments", 3, "Instruments")]),
        ("Power", [("powerplants", 1, "bool")]),
        ("Shields", [("level", 1, "float")]),
        ("Mode", [("mode", 1, "int")]),
        ("Panel", [("pwr", 1, "int"), ("radr", 7, "int"), ("misl", 10, "int")]),
        (
            "State",
            [
                ("class_name", 2, "str"),
                ("manufacturer", 3, "str"),
                ("annunciators", 7, "Panel"),
                ("flight", 8, "Flight"),
                ("power", 9, "Power"),
                ("shields", 10, "Shields"),
                ("master_mode", 12, "Mode"),
            ],
        ),
        ("Vehicle", [("state", 2, "State")]),
        ("Pod", [("type", 1, "int"), ("amount", 2, "uint")]),
        ("Weapons", [("countermeasures", 5, "Pod")]),
        ("Frame", [("vehicle", 3, "Vehicle"), ("weapons", 4, "Weapons")]),
    ):
        msg = file.message_type.add(name=name)
        for key, tag, kind in fields:
            field = msg.field.add(name=key, number=tag, label=3 if kind == "Pod" else 1)
            field.type = {"str": 9, "int": 5, "uint": 13, "bool": 8, "float": 2}.get(kind, 11)
            if field.type == 11:
                field.type_name = "." + kind
    desc = descriptor_pool.DescriptorPool().Add(file)
    return message_factory.GetMessageClass(desc.message_types_by_name["Frame"])


Frame = frame_type()


def decode(raw):
    frame = Frame.FromString(raw)
    state = frame.vehicle.state
    counts = {}
    for pod in frame.weapons.countermeasures:
        if pod.type in (1, 2):
            counts[pod.type] = counts.get(pod.type, 0) + pod.amount
    # VehicleShields is optional. An absent block is different from a
    # present block with level 0, which proto3 encodes as an empty message.
    shield = None
    if state.HasField("shields") and state.master_mode.mode != 1:  # NAV
        if 0 <= state.shields.level <= 1:
            shield = state.shields.level
    flight = state.flight
    # A present empty boost message represents depleted reserves in proto3.
    boost = None
    if flight.instruments.HasField("boost"):
        reserves = flight.instruments.boost.reserves
        if 0 <= reserves <= 1:
            boost = reserves
    agl = flight.instruments.radar_altitude
    # Proto3 also returns zero when no terrain reading is available.
    # SC reports FLT_MAX for out-of-range terrain. Never arm on that sentinel.
    float_max = 3.4028234663852886e38
    vsi = flight.instruments.vertical_speed_indicator
    if not math.isfinite(vsi) or abs(vsi) >= float_max:
        vsi = None
    if not math.isfinite(agl) or not 0 < agl < float_max:
        agl = None
    airborne = not flight.state.is_landed and flight.state.gear == 1  # retracted
    radar = state.annunciators.radr
    code = state.annunciators.misl
    return (
        state.class_name,
        state.manufacturer,
        STATES[code] if 0 <= code < len(STATES) else "unknown",
        counts.get(1),
        counts.get(2),
        (state.power.powerplants if state.HasField("power")
         else state.annunciators.pwr in (1, 3, 4, 5, 6)),
        shield,
        STATES[radar] if 0 <= radar < len(STATES) else "unknown",
        agl, airborne, vsi, boost,
    )


def action(frame, *, flashing="Inbound", steady="Lock"):
    ship, _, state = frame[:3]
    if not ship:
        return "Silent"
    return {"major_flashing": flashing, "major_on": steady}.get(state, "Silent")


class Stream:
    def __init__(self, key, address="127.0.0.1:2942"):
        self.events = SimpleQueue()
        self.last = 0
        self.call = None
        self.stop = threading.Event()
        self.channel = grpc.insecure_channel(
            address, options=[("grpc.enable_http_proxy", 0)]
        )
        threading.Thread(target=self.run, args=(key,), daemon=True).start()

    def check_stall(self, now):
        call = self.call
        if call and now - max(self.last, getattr(self, "started", now)) > 5:
            call.cancel()

    def close(self):
        self.stop.set()
        self.channel.close()

    def run(self, key):
        subscribe = self.channel.unary_stream(RPC, response_deserializer=decode)
        previous = None
        while not self.stop.is_set():
            status = "Disconnected"
            try:
                self.call = subscribe(
                    b"", metadata=(("authorization", "Bearer " + key),)
                )
                self.started = time.monotonic()
                for frame in self.call:
                    if self.stop.is_set():
                        return
                    now = time.monotonic()
                    if now - self.last > 1 or frame != previous:
                        self.events.put((now, time.time(), frame))
                    self.last = now
                    previous = frame
            except grpc.RpcError as exc:
                status = exc.code().name
            except (ValueError, RuntimeError):
                status = "Connection closed"
            if self.stop.is_set():
                return
            self.call = None
            previous = None
            self.events.put((time.monotonic(), time.time(), ("", "", status)))
            if status in ("UNAUTHENTICATED", "PERMISSION_DENIED"):
                return
            self.stop.wait(2)
