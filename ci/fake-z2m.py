#!/usr/bin/env python3
"""A fake Zigbee2MQTT for the end-to-end tests: two colour bulbs in a
group, a remote, and answers to the bridge requests prmpd sends (joining
adds a third bulb). Uses mosquitto_sub/mosquitto_pub.

Usage: fake-z2m.py PORT
"""
import json
import subprocess
import sys
import threading

PORT = sys.argv[1]
BASE = "zigbee2mqtt"
lock = threading.Lock()


def bulb(name, ieee):
    return {
        "friendly_name": name, "ieee_address": ieee, "type": "Router", "power_source": "Mains (single phase)",
        "supported": True, "interview_completed": True,
        "definition": {"vendor": "IKEA", "model": "LED2109G6", "description": "TRADFRI bulb E27 CWS 806 lm",
                       "exposes": [{"type": "light", "features": [
                           {"name": "state"}, {"name": "brightness"},
                           {"name": "color_temp", "value_min": 250, "value_max": 454},
                           {"type": "composite", "name": "color_xy", "property": "color"}]}]},
    }


devices = [
    {"friendly_name": "Coordinator", "ieee_address": "0x00", "type": "Coordinator"},
    bulb("Sofa", "0x0000000000000001"),
    bulb("Shelf", "0x0000000000000002"),
    {"friendly_name": "Remote", "ieee_address": "0x0000000000000010", "type": "EndDevice", "power_source": "Battery",
     "supported": True, "interview_completed": True,
     "definition": {"vendor": "IKEA", "model": "E1524/E1810", "description": "TRADFRI remote control",
                    "exposes": [{"type": "numeric", "name": "battery"},
                                {"type": "enum", "name": "action", "property": "action",
                                 "values": ["toggle", "brightness_up_click", "arrow_left_click", "arrow_right_click"]}]}},
]
groups = [{"id": 1, "friendly_name": "Living room", "members": [
    {"ieee_address": "0x0000000000000001", "endpoint": 1}, {"ieee_address": "0x0000000000000002", "endpoint": 1}]}]
states = {
    "Sofa": {"state": "OFF", "brightness": 100, "color_mode": "xy", "color": {"x": 0.5, "y": 0.4}},
    "Shelf": {"state": "ON", "brightness": 60, "color_mode": "color_temp", "color_temp": 370},
    "Remote": {"battery": 87},
}


def pub(topic, payload, retain=False):
    args = ["mosquitto_pub", "-p", PORT, "-t", f"{BASE}/{topic}", "-m", json.dumps(payload)]
    if retain:
        args.append("-r")
    subprocess.run(args, check=False)


def publish_all():
    pub("bridge/devices", devices, retain=True)
    pub("bridge/groups", groups, retain=True)


def find_dev(key):
    return next((d for d in devices if key in (d["friendly_name"], d["ieee_address"])), None)


def find_group(key):
    return next((g for g in groups if key in (g["friendly_name"], g["id"], str(g["id"]))), None)


def set_state(name, cmd):
    st = states.setdefault(name, {})
    for k, v in cmd.items():
        if k == "state":
            st["state"] = {"TOGGLE": "OFF" if st.get("state") == "ON" else "ON"}.get(v, v)
        elif k == "brightness":
            st["brightness"] = v
        elif k == "brightness_step":
            st["brightness"] = min(max(st.get("brightness", 0) + v, 1), 254)
        elif k == "color":
            st["color_mode"] = "xy"
            st["color"] = {"x": v.get("x", 0.6), "y": v.get("y", 0.35)}
        elif k == "color_temp":
            st["color_mode"] = "color_temp"
            st["color_temp"] = v
    pub(name, st, retain=True)


def join_new_bulb():
    ieee = "0x0000000000000003"
    if find_dev(ieee):
        return
    pub("bridge/event", {"type": "device_joined", "data": {"friendly_name": ieee, "ieee_address": ieee}})
    pub("bridge/event", {"type": "device_interview", "data": {"friendly_name": ieee, "ieee_address": ieee, "status": "started"}})
    with lock:
        devices.append(bulb(ieee, ieee))
        states[ieee] = {"state": "ON", "brightness": 254, "color_mode": "color_temp", "color_temp": 300}
        pub(ieee, states[ieee], retain=True)
        publish_all()
    pub("bridge/event", {"type": "device_interview",
                         "data": {"friendly_name": ieee, "ieee_address": ieee, "status": "successful", "supported": True}})


def request(what, req):
    """The answer's data, or raise ValueError with the error message."""
    if what == "permit_join":
        t = int(req.get("time", 0))
        if t > 0:
            threading.Timer(1.0, join_new_bulb).start()
        return {"time": t}
    if what == "device/rename":
        d = find_dev(req["from"])
        if not d:
            raise ValueError(f"Device '{req['from']}' does not exist")
        if find_dev(req["to"]) or find_group(req["to"]):
            raise ValueError(f"Friendly name '{req['to']}' is already in use")
        states[req["to"]] = states.pop(d["friendly_name"], {})
        d["friendly_name"] = req["to"]
        return {"from": req["from"], "to": req["to"]}
    if what == "device/remove":
        d = find_dev(req["id"])
        if not d:
            raise ValueError(f"Device '{req['id']}' does not exist")
        devices.remove(d)
        for g in groups:
            g["members"] = [m for m in g["members"] if m["ieee_address"] != d["ieee_address"]]
        return {"id": req["id"], "force": req.get("force", False)}
    if what in ("device/bind", "device/unbind"):
        if not find_dev(req["from"]) or not (find_group(req["to"]) or find_dev(req["to"])):
            raise ValueError("Source or target does not exist")
        return {"from": req["from"], "to": req["to"], "clusters": ["genOnOff", "genLevelCtrl"], "failed": []}
    if what == "group/add":
        if find_group(req["friendly_name"]) or find_dev(req["friendly_name"]):
            raise ValueError("Friendly name is already in use")
        gid = max([g["id"] for g in groups] + [0]) + 1
        groups.append({"id": gid, "friendly_name": req["friendly_name"], "members": []})
        return {"friendly_name": req["friendly_name"], "id": gid}
    if what == "group/remove":
        g = find_group(req["id"])
        if not g:
            raise ValueError(f"Group '{req['id']}' does not exist")
        groups.remove(g)
        return {"id": req["id"]}
    if what == "group/rename":
        g = find_group(req["from"])
        if not g:
            raise ValueError(f"Group '{req['from']}' does not exist")
        g["friendly_name"] = req["to"]
        return {"from": req["from"], "to": req["to"]}
    if what in ("group/members/add", "group/members/remove"):
        g, d = find_group(req["group"]), find_dev(req["device"])
        if not g or not d:
            raise ValueError("Group or device does not exist")
        g["members"] = [m for m in g["members"] if m["ieee_address"] != d["ieee_address"]]
        if what.endswith("add"):
            g["members"].append({"ieee_address": d["ieee_address"], "endpoint": 1})
        return {"group": req["group"], "device": req["device"]}
    raise ValueError(f"Request '{what}' is not supported")


def main():
    publish_all()
    for name, st in states.items():
        pub(name, st, retain=True)
    sub = subprocess.Popen(
        ["mosquitto_sub", "-p", PORT, "-F", "%t\t%p", "-t", f"{BASE}/bridge/request/#", "-t", f"{BASE}/+/set", "-t", f"{BASE}/+/get"],
        stdout=subprocess.PIPE, text=True)
    print("fake Zigbee2MQTT ready", flush=True)
    for line in sub.stdout:
        topic, _, payload = line.rstrip("\n").partition("\t")
        try:
            req = json.loads(payload) if payload else {}
        except ValueError:
            continue
        rest = topic[len(BASE) + 1:]
        with lock:
            if rest.startswith("bridge/request/"):
                what = rest[len("bridge/request/"):]
                tx = req.get("transaction")
                try:
                    data = request(what, req)
                    answer = {"status": "ok", "data": data}
                    if what != "permit_join":
                        publish_all()
                except (ValueError, KeyError) as e:
                    answer = {"status": "error", "data": {}, "error": str(e)}
                if tx is not None:
                    answer["transaction"] = tx
                pub(f"bridge/response/{what}", answer)
            elif rest.endswith("/set"):
                name = rest[:-4]
                g = find_group(name)
                if g:
                    for m in g["members"]:
                        d = find_dev(m["ieee_address"])
                        if d:
                            set_state(d["friendly_name"], req)
                elif find_dev(name):
                    set_state(name, req)
            elif rest.endswith("/get"):
                name = rest[:-4]
                if name in states:
                    pub(name, states[name], retain=True)


if __name__ == "__main__":
    main()
