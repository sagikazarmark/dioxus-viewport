"""Check a completed Chromium qualification trace. Reject incomplete runs."""
import json
import math
import os
import re
import statistics
import sys


METRICS = (("heap","usedSize"),("heap","embedderHeapUsedSize"),
           ("heap","backingStorageSize"),("dom","nodes"),
           ("dom","jsEventListeners"),(None,"wasm"))


def recurring_growth(values):
    """Look for repeated increases even after warm-up drops or long plateaus."""
    score = rises = falls = 0
    late = statistics.median(values[-5:])
    for i in range(len(values)-2,-1,-1):
        x = values[i]
        rises += values[i+1]>x
        falls += values[i+1]<x
        score += sum((y>x)-(y<x) for y in values[i+1:])
        n = len(values)-i
        if rises<3:
            continue
        # A collection at the final checkpoint can hide a sustained rise.
        if values[-1]<=x and (n<10 or late<=statistics.median(values[i:i+5])):
            continue
        # A monotone staircase or a strong upward rank trend on a suffix.
        # A flag requests review; it doesn't demonstrate a retained object.
        if not falls or (n>=10 and (rises>=.8*(n-1) or score>=n*(n-1)/4)):
            return i
    return None


def compare_series(label, field, values, issues):
    """Compare like states; flag a recurring rise even below one percent."""
    early,late = (statistics.median(v) for v in (values[:5],values[-5:]))
    print(label,field,"first/last five medians, peak",early,late,max(values))
    initial = min(early,values[0])
    limit = initial if field in ("nodes","jsEventListeners","wasm") else initial*1.01
    onset = recurring_growth(values)
    if onset is None and values[-1]<values[-2]:
        # A ten-batch phase can have fewer than ten observations after a
        # warm-up drop. Check for a staircase up to the final collection.
        onset = recurring_growth(values[:-1])
    if max(late,values[-1]) > limit or max(values)>2*initial:
        issues.append((label,field,"growth or peak",early,late,values[-1],max(values)))
    elif onset is not None:
        issues.append((label,field,"recurring growth","suffix",onset,values[onset],max(values[onset:]),values[-1]))
    # Flag a rebound above two consecutive lower checkpoints even if the
    # initial warm-up was higher. Report the first such transition only.
    low = max(values[:2])
    for i in range(2,len(values)-1):
        low = min(low,max(values[i-2:i]))
        if min(values[i:i+2])>1.01*low:
            issues.append((label,field,"sustained rebound",low,i,values[i:i+2]))
            break


def active_intervals(samples, events, stall):
    windows = ([(events[0],events[179]), (events[180],events[-1])] if stall
               else [(events[0],events[-1])])
    return [b-a for a,b in zip(samples,samples[1:])
            if any(start<=a<b<=end for start,end in windows)]


def retention(rows, issues):
    """Keep setup changes and peaks visible even if every later batch is flat."""
    for group,field in METRICS:
        values = [(r[group] if group else r)[field] for r in rows]
        peak = max(values)
        if peak > 2*values[0]:
            issues.append(("peak",field,values.index(peak),peak))
        limit = values[0]*(1.01 if group=="heap" else 1)
        high = [i for i,(r,v) in enumerate(zip(rows,values)) if v>limit and
                (r["mode"]!="hour" or r["phase"] in ("idle","complete"))]
        if high:
            issues.append(("above start",field,values[0],"first/last row",high[0],high[-1],
                           "count",len(high),"end",values[-1]))
        if rows[0]["mode"]=="hour":
            for phase in ("moving","churn"):
                cohort=[values[i+1] for i,r in enumerate(rows[:-1])
                        if r["phase"]==phase and rows[i+1]["phase"]=="idle"]
                if len(cohort)>=10:
                    compare_series("idle after "+phase,field,cohort,issues)
            if rows[0]["schema"]==5 and group=="heap":
                restored=[r["restoreHeap"][field] for r in rows if r["phase"]=="moving"]
                assert all(type(v) is int and v>0 for v in restored)
                compare_series("restore",field,restored,issues)


def clock(value):
    return type(value) in (float,int) and math.isfinite(value) and value>=0


def validate(rows):
    assert 2<=len(rows)<=242, "unexpected trace length"
    first, last = rows[0], rows[-1]
    assert first["phase"] == "start" and last["phase"] == "complete"
    mode = first["mode"]
    assert first["schema"] in (4,5) and re.fullmatch("[a-f0-9]{64}",first["bundle"])
    assert first["n"]==0 and last["n"]==1 and last["draws"]==rows[-2]["draws"]
    assert first["created"]==3 and first["uploads"]==27 and first["adapter"].startswith("WebGL2")
    assert first["bundle"]==os.environ.get("BUNDLE",first["bundle"])
    if "FORCE_GC" in os.environ:
        assert first["gc"] == (os.environ["FORCE_GC"]!="0")
    if first["schema"]==5 and "QUALIFY_RELOAD" in os.environ:
        assert os.environ["QUALIFY_RELOAD"] in ("0","1")
        expected="reload" if os.environ["QUALIFY_RELOAD"]=="1" else "navigate"
        assert first["navigation"]==expected, "navigation mismatch"
    assert mode==os.environ.get("QUALIFY",mode)
    if "REVISION" in os.environ:
        assert first["revision"]==os.environ["REVISION"]
    for r in rows:
        assert all(r[key]==first[key] for key in ("schema","browser","flags","revision","bundle","dpr"))
        assert r["visibility"]=="visible" and r["retainedTimes"]==1
        assert r["browser"] and r["errors"]==[] and 0<r["dpr"]<=10 and r["created"]>=3
        assert all(len(pair)==2 and all(type(v) is int for v in pair) for pair in r["size"])
        assert min(map(min,r["size"]))>1 and min(r["dom"][k] for k in ("nodes","jsEventListeners"))>0
        assert all(r["heap"][key]>0 for key in ("usedSize","backingStorageSize","embedderHeapUsedSize"))
        assert r["dom"]["documents"]>=1 and type(r["gc"]) is bool
        if first["schema"]==5:
            assert r["navigation"]==first["navigation"] and r["navigation"] in ("navigate","reload")
            assert clock(r["timeOrigin"]) and r["timeOrigin"]==first["timeOrigin"] and r["timeOrigin"]>0
            assert r["toolsOpen"] is (r["phase"]=="scene")
            assert type(r["elements"]) is int and r["elements"]>0
        assert all(type(v) is int and v>=0 for v in [r["n"],r["created"],r["uploads"],r["late"],
            r["wasm"],*r["draws"],*r["dom"].values(),*r["heap"].values()])
        assert clock(r["time"]), "invalid performance clock"
    for a,b in zip(rows,rows[1:]):
        assert all(x<=y for x,y in zip(a["draws"],b["draws"]))
        assert a["uploads"]<=b["uploads"] and a["created"]<=b["created"]
        if a["phase"]!=b["phase"]:
            assert (a["created"],a["uploads"])==(b["created"],b["uploads"])
    assert [r["phase"] for r in rows].count("complete")==1
    assert [r["phase"] for r in rows].count("start")==1
    assert mode in ("hour", "stress", "motion", "smoke")
    assert all(r["mode"] == mode and r["gc"] == first["gc"] and not r["late"]
               and not r["errors"] and len(r["draws"]) == len(r["size"]) == 3
               and min(r["draws"]) > 0 and min(map(min, r["size"])) > 0
               and r["wasm"] > 0 and r["adapter"].split("; fallback")[0] ==
                   first["adapter"].split("; fallback")[0] for r in rows)
    assert all(a["time"] < b["time"] and a["wasm"]<=b["wasm"] for a,b in zip(rows, rows[1:]))
    issues = []
    documents = [(r["phase"],r["n"],r["dom"]["documents"]) for r in rows if r["dom"]["documents"]!=1]
    if documents:
        # A reload can leave an uncollected document. Keep the HOLD without
        # skipping all later activity, batch and retention checks.
        print("extra documents",len(documents),"first/last",documents[0],documents[-1],file=sys.stderr)
        issues.append(("extra documents",len(documents),documents[0],documents[-1]))
    if mode in ("stress","hour"):
        retention(rows,issues)
        for a,b in zip(rows,rows[1:]):
            if a["phase"]==b["phase"] and a["n"]!=0:
                continue
            for key,field in METRICS:
                x,y=[(r[key] if key else r)[field] for r in (a,b)]
                if mode=="hour" and a!=first and b!=last and field!="wasm":
                    continue  # Compare equivalent idle samples below.
                if y>x*1.01 or (field in ("jsEventListeners","wasm") and y>x):
                    issues.append(("review transition",a["phase"],b["phase"],b["n"],field,x,y))
    print(mode, "forced GC:", first["gc"], first["adapter"])
    if mode == "hour":
        assert last["time"] - first["time"] >= 3600000
        assert rows[-2]["elapsed"] >= 3600000
        assert rows[-2]["time"]-first["time"]>=3600000
        assert last["time"]-rows[-2]["time"]<5000
        assert rows[-2]["phase"]=="idle"
        assert len(rows[1:-1])==240, "expected 60 complete cycles"
        fraction=sum(min(15000,r["activeMs"]) for r in rows[1:-1])/(last["time"]-first["time"])
        if not .95<=fraction<=1.001:
            issues.append(("activity fraction",fraction))
        for i, r in enumerate(rows[1:-1]):
            assert clock(r["elapsed"]) and clock(r["activeMs"])
            assert r["phase"] == ["moving","idle","churn","idle"][i%4] and r["n"] == i+1
            assert 14990 <= r["time"] - rows[i]["time"] < 30000
            assert abs(r["elapsed"]-(r["time"]-first["time"]))<2000
            assert r["uploads"]==first["uploads"] and r["created"]==first["created"]
            assert 14990<=r["activeMs"]<=r["time"]-rows[i]["time"]+5
            assert type(r["actions"]) is int
            if first["schema"]==5:
                assert all(clock(r[key]) for key in ("maxGapMs","drainMs","lastActionMs"))
                gap=150 if r["phase"]=="moving" else 400
                assert 0<r["maxGapMs"]<=gap and 0<=r["drainMs"]<=150, "timer or drain stall"
                assert r["activeMs"]<=15000+gap
                assert r["activeMs"]+r["drainMs"]<=r["time"]-rows[i]["time"]+5
                if r["phase"]=="idle":
                    assert r["lastActionMs"]==0
                else:
                    assert 0<r["lastActionMs"]<=15001
                    assert 0<=r["activeMs"]-r["lastActionMs"]<=r["maxGapMs"]+1
                    assert r["activeMs"]<=(r["actions"]+1)*r["maxGapMs"]+1, "impossible action cadence"
                    assert r["lastActionMs"]<=r["actions"]*r["maxGapMs"]+1, "impossible last action"
            prev=rows[i]["draws"]
            delta=[a-b for a,b in zip(r["draws"],prev)]
            if r["phase"]=="moving":
                assert 300<=r["actions"]<=460
                if first["schema"]==5:
                    before=r["afterRestore"]
                    assert len(before)==3 and all(type(n) is int for n in before)
                    assert all(1<=n-p<=2 for n,p in zip(before,prev)), "missing or excessive restore draws"
                    assert all(r["restoreHeap"][key]>0 for group,key in METRICS if group=="heap")
                    delta=[a-b for a,b in zip(r["draws"],before)]
                    assert delta[1:]==[0,0], "secondary view redrew during main camera motion"
                else:
                    # Older traces combined restore and camera commands.
                    assert all(1<=d<=2 for d in delta[1:]), "secondary restore count"
                    delta[0]-=1
                if delta[0]!=r["actions"]:
                    issues.append(("camera submission count",r["n"],r["actions"],delta[0]))
            elif r["phase"]=="idle":
                assert r["actions"]==0 and delta==[0,0,0]
            else:
                assert 50<=r["actions"]<=61
                # The driver toggles edges only every 250 ms, on all views.
                assert delta==[r["actions"]]*3, ("linked submissions",r["n"],delta,r["actions"])
                if first["schema"]==5:
                    assert r["churnDeltas"]==[[1,1,1]]*r["actions"], ("missed or duplicate draw",r["n"])
        for field,get in (("usedSize",lambda r:r["heap"]["usedSize"]),
                          ("embedder",lambda r:r["heap"]["embedderHeapUsedSize"]),
                          ("backing",lambda r:r["heap"]["backingStorageSize"]),
                          ("nodes",lambda r:r["dom"]["nodes"]),
                          ("listeners",lambda r:r["dom"]["jsEventListeners"]),
                          ("wasm",lambda r:r["wasm"])):
            values=[get(r) for r in rows if r["phase"]=="idle"]
            early,late=statistics.median(values[:10]),statistics.median(values[-10:])
            print("hour idle",field,early,late,max(values))
            if (max(late,values[-1])>early*1.01
                    or (field in ("nodes","listeners","wasm") and max(late,values[-1])>early)):
                issues.append(("hour",field,early,late,values[-1]))
    else:
        expected=["start"]+["wheel"]*{"motion":5,"smoke":1,"stress":0}[mode]
        if mode!="motion":
            for name,count in dict(cancel=10,loss=10,mount=10,resize=10,scene=50,motion=100).items():
                expected += [name]*(2 if mode=="smoke" else count+1)
        assert [r["phase"] for r in rows]==expected+["complete"]
    if mode in ("motion","smoke"):
        wheels = [r for r in rows if r["phase"] == "wheel"]
        assert [r["hz"] for r in wheels] == ([60] if mode == "smoke" else [30,60,120,"irregular","stall"])
        for prev,r in zip(rows,wheels):
            rate, events = r["hz"], r["events"]
            assert type(rate) in (str,int)
            times, left, right = r["times"]
            assert all(clock(t) for t in events) and all(clock(t) for t in times)
            assert left==right==[] and r["uploadDelta"] == 0
            assert len(times)<=len(events) and all(a<b for a,b in zip(times,times[1:]))
            assert r["uploadsBefore"]==r["uploads"]==prev["uploads"]
            assert r["created"]==first["created"]
            assert len(times)>5 and len(r["baseline"])==3
            assert all(0<=b-a<=2 for a,b in zip(prev["draws"],r["baseline"]))
            assert [a-b for a,b in zip(r["draws"],r["baseline"])]==[len(times),0,0]
            assert len(events) == r["n"] == (30 if mode=="smoke" else 900 if rate==120 else 500)
            assert all(a<b for a,b in zip(events,events[1:])), "non-increasing input timestamps"
            assert prev["time"]<=events[0] <= times[0] and times[-1] <= r["time"]
            assert times[0]-events[0]<150
            assert events[-1]<=times[-1] and times[-1]-events[-1]<=150, "late final response"
            if rate=="stall":
                assert 200<=events[180]-events[179]<=400
                assert abs(1000*(len(events)-1)/(events[-1]-events[0]-250)-60)<6
                for series in (events,times):
                    gaps=[(a,b) for a,b in zip(series,series[1:]) if b-a>150]
                    assert len(gaps)==1 and gaps[0][0]<events[179]+150 and gaps[0][1]>=events[180]
                    a,b=gaps[0]
                    assert abs(a-events[179])<=150 and b-events[180]<=150, "stall boundary service gap"
            elif rate=="irregular":
                gaps=[b-a for a,b in zip(events,events[1:])]
                assert all(abs(statistics.median(gaps[i::4])-expected)<5
                           for i,expected in enumerate([7,31,20,9]))
            elif type(rate) is int:
                actual=1000*(len(events)-1)/(events[-1]-events[0])
                assert abs(actual-rate)/rate<0.1
            for kind, samples in (("events",events),("CPU submits",times)):
                dt = sorted(b-a for a,b in zip(samples,samples[1:]))
                assert min(dt)>=0 and all(map(math.isfinite, dt))
                p95, p99 = [dt[math.ceil(p*len(dt))-1] for p in (0.95,0.99)]
                print(rate,kind,len(dt),"median/p95/p99/max ms",
                      *[round(v,3) for v in (statistics.median(dt),p95,p99,max(dt))])
                if mode=="motion":
                    active=sorted(active_intervals(samples,events,rate=="stall"))
                    active95=active[math.ceil(.95*len(active))-1] if active else math.inf
                    print(rate,kind,"active n / p95",len(active),round(active95,3))
                    if len(active)<300 or (rate==60 and max(p95,active95)>33):
                        issues.append((rate,kind,"insufficient intervals or p95 miss"))
                if max(dt)>(400 if rate=="stall" else 150):
                    issues.append((rate,kind,"unexplained gap",max(dt)))
            print("demand minus submissions",len(events)-len(times))
    if mode in ("stress","smoke"):
        for phase, target in dict(cancel=1000,loss=100,mount=1000,resize=1000,scene=5000,motion=10000).items():
            block = [r for r in rows if r["phase"] == phase]
            step=10 if phase=="loss" else 100
            assert [r["n"] for r in block] == ([0,4] if mode=="smoke" else list(range(0,target+1,step)))
            if phase!="cancel" and block[-1]["wasm"]>block[0]["wasm"]:
                issues.append((phase,"capacity increased",block[0]["wasm"],block[-1]["wasm"]))
            for a,b in zip(block,block[1:]):
                delta = [y-x for x,y in zip(a["draws"],b["draws"])]
                count=b["n"]-a["n"]
                if b["time"]-a["time"]<count or max(delta)>count*2+2:
                    issues.append(("batch cadence",phase,b["n"],delta))
                assert b["delta"] == delta
                assert b["uploads"]-a["uploads"] == b["uploadDelta"]
                expected={"cancel":3,"loss":1,"mount":3}.get(phase,0)
                assert b["uploadDelta"]==9*(b["created"]-a["created"])
                assert b["created"]-a["created"] == expected*(1 if phase=="cancel" else b["n"]-a["n"])
                if phase=="cancel":
                    assert delta == [1,1,1]
                elif phase in ("motion","loss"):
                    assert delta[0]>=b["n"]-a["n"] and delta[1:]==[0,0]
                    if phase=="motion":
                        assert not b["uploadDelta"]
                else:
                    assert min(delta) >= b["n"]-a["n"]
            for name,get in (("JS",lambda r:r["heap"]["usedSize"]), ("wasm",lambda r:r["wasm"]),
                             ("backing",lambda r:r["heap"]["backingStorageSize"]),
                             ("embedder",lambda r:r["heap"]["embedderHeapUsedSize"]),
                             ("listeners",lambda r:r["dom"]["jsEventListeners"]),
                             ("nodes",lambda r:r["dom"]["nodes"])):
                values = list(map(get,block))
                print(phase,name,"start/first/last/max",values[0],values[1],values[-1],max(values))
                if len(values)>=10:
                    if len(values)>10:
                        compare_series(phase,name,values[1:],issues)
                    if name=="listeners" and values[-1]>values[0]+(2 if phase=="cancel" else 0):
                        issues.append((phase,name,"growth since start",values[0],values[-1]))
                    early=statistics.median(values[1:4])
                    late=statistics.median(values[-3:])
                    if values[-1]>early*1.01:
                        issues.append((phase,name,"endpoint",early,values[-1]))
                    if late>early*1.01 or (name=="listeners" and late>early):
                        issues.append((phase,name,early,late))
    if issues:
        raise SystemExit(f"HOLD: investigate {issues}")


def check(path):
    with open(path) as file:
        validate([json.loads(line,parse_constant=lambda v:sys.exit(f"invalid constant {v}")) for line in file])


if __name__ == "__main__":
    if not __debug__ or len(sys.argv)!=2:
        raise SystemExit("use python3 tests/trace.py TRACE without -O")
    check(sys.argv[1])
