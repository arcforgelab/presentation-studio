#!/usr/bin/env python3
"""End-to-end recovery with a genuine operator and its own isolated show only."""
from pathlib import Path
import argparse
import json
import os
import signal
import subprocess
import time
import urllib.request
import uuid
from capture_interface_states import allocated_port, owned_runtime_health, stop_capture_runtime, stop_operator
from capture_operator_reference import request
from verify_output_windows import eventually


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--binary",type=Path,default=Path("target/debug/presenter"))
    options=parser.parse_args()
    if not os.environ.get("WAYLAND_DISPLAY","").startswith("wayland-studio-test"):
        parser.error("Run inside scripts/verify_virtual_displays.py")
    out=options.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    state=out/"workspace"/"demo"/"show-state"
    port=allocated_port()
    base=f"http://127.0.0.1:{port}"
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with (out/"operator.log").open("w") as log:
        process=subprocess.Popen([str(options.binary.absolute()),"--demo","--data-dir",str(out/"workspace"),
            "--port",str(port),"--language","ru","--window-size","1280x720"],
            start_new_session=True,stdout=log,stderr=log,stdin=subprocess.DEVNULL)
        report={"operator_pid":process.pid}
        def owned():
            return owned_runtime_health(base,process,state)
        def apply(health,action):
            assert owned()["pid"]==health["pid"]
            payload=dict(protocol_version=health["protocol_version"],request_id=str(uuid.uuid4()),command=action)
            data=json.dumps(payload).encode()
            with opener.open(urllib.request.Request(base+"/command",data=data,headers={"Content-Type":"application/json"}),timeout=5) as response:
                result=json.load(response)
                assert result["accepted"],result
                return result["state"]
        def shutdown():
            stop_operator(process)
            stop_capture_runtime(base,None,process,state,report)
        try:
            first=eventually(owned,"operator-launched runtime")
            report["first_pid"]=first["pid"]
            eventually(lambda:request(base,"/workspace")["presentations"],"workspace handshake")
            catalog=request(base,"/workspace")
            doc=catalog["presentations"][0]
            cue=doc["slides"][0]
            apply(first,dict(type="take",presentation_name=doc["name"],slide=cue,next=None))
            apply(first,dict(type="set_message",text="Runtime recovery check"))
            timer=dict(id="clock",name="Timer",duration_seconds=60.,remaining_seconds=30.,running=True)
            apply(first,dict(type="set_timer",timer=timer))
            # Verify identity immediately before terminating only our own test process.
            assert owned()["pid"]==first["pid"]
            assert int(Path(f"/proc/{first['pid']}/stat").read_text().split()[3])==process.pid
            start=time.monotonic()
            os.kill(first["pid"],signal.SIGKILL)
            def restarted():
                assert process.poll() is None
                result=owned()
                return result if result["pid"]!=first["pid"] else None
            second=eventually(restarted,"restart after forced process loss",25)
            assert second["instance_id"]==first["instance_id"]
            report["restart_ms"]=round((time.monotonic()-start)*1000)
            report["second_pid"]=second["pid"]
            restored=request(base,"/state")
            assert restored["current"]["id"]==cue["id"]
            assert restored["message"]=="Runtime recovery check"
            timer=next(t for t in restored["timers"] if t["id"]=="clock")
            assert not timer["running"] and 0.<timer["remaining_seconds"]<=30.
            assert not any(t["running"] for t in restored["timers"])
            assert not Path(f"/proc/{first['pid']}").exists(),"old runtime not reaped"
            report["restored_slide_and_message"]=True
            report["old_pid_reaped"]=True
            report["timer_paused_on_recovery"]=True
            apply(second,dict(type="set_message",text="Reconnected"))
            stop_operator(process)
            assert owned()["pid"]==second["pid"]
            assert request(base,"/state")["message"]=="Reconnected"
            report["show_survived_operator_loss"]=True
        finally:
            shutdown()
        assert report.get("own_runtime_stopped")
        (out/"evidence.json").write_text(json.dumps(report,indent=2)+"\n")
        print(json.dumps(report))


if __name__=="__main__":
    main()
