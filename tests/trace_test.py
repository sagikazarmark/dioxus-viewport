"""Synthetic controls for the checker. These rows are never release evidence."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import os
import unittest
from unittest.mock import patch

from trace import active_intervals, validate


def fixture(mode, schema=5):
    rows = []
    time = 1000
    draws = [2]*3
    contexts = 3
    heap = dict(usedSize=2000000, backingStorageSize=100000, embedderHeapUsedSize=700000)

    def emit(phase, n, **fields):
        rows.append(dict(mode=mode, schema=schema, phase=phase, n=n, time=time,
                         revision="1"*40, bundle="a"*64, browser="synthetic", flags="GL",
                         gc=True, adapter="WebGL2 synthetic", dpr=1, visibility="visible",
                         size=[[320,240]]*3, draws=draws.copy(), late=0, retainedTimes=1,
                         created=contexts, uploads=contexts*9, errors=[], wasm=2097152,
                         dom=dict(documents=1, nodes=328, jsEventListeners=42), heap=heap.copy(),
                         toolsOpen=phase=="scene", elements=160, navigation="navigate",
                         timeOrigin=1000, **fields))

    emit("start",0)
    if mode=="hour":
        for i in range(240):
            phase=("moving","idle","churn","idle")[i%4]
            actions={"moving":450, "churn":60, "idle":0}[phase]
            time+=15050
            extra={}
            if phase=="moving":
                draws=[v+1 for v in draws]
                if schema==5:
                    extra=dict(afterRestore=draws.copy(),restoreHeap=heap.copy())
                draws[0]+=actions
            else:
                draws=[v+actions for v in draws]
                if phase=="churn" and schema==5:
                    extra=dict(churnDeltas=[[1]*3 for _ in range(actions)])
            emit(phase,i+1,actions=actions,activeMs=15020,elapsed=time-1000,
                 lastActionMs=(14990 if phase=="moving" else 14800 if phase=="churn" else 0),
                 maxGapMs=40 if phase=="moving" else 255,drainMs=20,**extra)
    else:
        for phase,batches in dict(cancel=10,loss=10,mount=10,resize=10,scene=50,motion=100).items():
            time+=50
            emit(phase,0)
            step=10 if phase=="loss" else 100
            for i in range(batches):
                time+=step*35
                new=dict(cancel=3,loss=step,mount=3*step).get(phase,0)
                contexts+=new
                delta=[step,0,0] if phase in ("motion","loss") else [1 if phase=="cancel" else step]*3
                draws=[v+d for v,d in zip(draws,delta)]
                emit(phase,(i+1)*step,delta=delta,uploadDelta=new*9)
    time+=50
    emit("complete",1)
    return rows


class TraceTests(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.dict(os.environ,{},clear=True))
        self.enterContext(redirect_stdout(StringIO()))
        self.err=self.enterContext(redirect_stderr(StringIO()))

    def test_valid(self):
        for schema in (4,5):
            for mode in ("hour","stress"):
                validate(fixture(mode,schema))

    def test_lost_churn_submissions(self):
        for schema in (4,5):
            for view in range(3):
                for loss in (1,59):
                    rows=fixture("hour",schema)
                    missing=0
                    for row in rows:
                        if row["phase"]=="churn":
                            missing+=loss
                        row["draws"][view]-=missing
                        if "afterRestore" in row:
                            row["afterRestore"][view]-=missing
                    self.assertEqual(missing,loss*60)
                    with self.assertRaisesRegex(AssertionError,"linked submissions"):
                        validate(rows)

    def test_restore_cannot_mask_motion(self):
        rows=fixture("hour")
        rows[1]["afterRestore"][1]-=1
        with self.assertRaisesRegex(AssertionError,"restore draws"):
            validate(rows)

    def test_equal_totals_cannot_mask_missed_toggle(self):
        rows=fixture("hour")
        rows[3]["churnDeltas"][0][2]=0
        rows[3]["churnDeltas"][1][2]=2
        with self.assertRaisesRegex(AssertionError,"missed or duplicate"):
            validate(rows)

    def test_extra_documents_still_checks_later_batches(self):
        rows=fixture("stress")
        for row in rows:
            row["gc"]=False
        rows[0]["dom"]["documents"]=6
        with self.assertRaisesRegex(SystemExit,"extra documents"):
            validate(rows)
        rows[-2]["delta"][0]+=1
        with self.assertRaises(AssertionError):
            validate(rows)
        self.assertIn("extra documents",self.err.getvalue())

    def test_navigation(self):
        rows=fixture("stress")
        with patch.dict(os.environ,QUALIFY_RELOAD="1"):
            with self.assertRaisesRegex(AssertionError,"navigation mismatch"):
                validate(rows)
            for r in rows:
                r["navigation"]="reload"
            validate(rows)

    def test_comparable_growth(self):
        rows=fixture("hour")
        for i,r in enumerate(rows[1:-1:4]):
            r["restoreHeap"]["embedderHeapUsedSize"]+=20000*i
        with self.assertRaisesRegex(SystemExit,"restore.*embedderHeapUsedSize"):
            validate(rows)
        for increment,reason in [(400,"growth or peak"),(75,"recurring growth")]:
            rows=fixture("hour")
            for i,r in enumerate(rows[4:-1:4]):
                r["heap"]["usedSize"]=1000000+increment*i
            rows[-1]["heap"]=rows[-2]["heap"].copy()
            with self.assertRaisesRegex(SystemExit,"idle after churn.*"+reason):
                validate(rows)

    def test_pauses_and_drain_are_not_active(self):
        events=[i*16+(250 if i>=180 else 0) for i in range(302)]
        samples=[t+5 for t in events]
        self.assertEqual(len(active_intervals(samples,events,True)),298)
        self.assertEqual(len(active_intervals(samples,events,False)),300)

    def test_early_step_and_staircase(self):
        for series in (lambda i:3000000 if i else 2000000,lambda i:2000000+300*(i//2)):
            rows=fixture("hour")
            for i,r in enumerate(rows[1:-1:4]):
                r["restoreHeap"]["usedSize"]=series(i)
            with self.assertRaisesRegex(SystemExit,"restore.*usedSize"):
                validate(rows)

    def test_noisy_staircase_and_rebound(self):
        for series,reason in (
            (lambda i:2000000+300*(i//2)-(8 if i==31 else 0),"recurring growth"),
            (lambda i:2000000+300*max(0,(i-44)//2)-(8 if i==51 else 0),"recurring growth"),
            (lambda i:2020000 if i<5 else 2000000+300*(i-5),"recurring growth"),
            (lambda i:2000000 if i<2 else 1000000 if i<4 else 1500000,"sustained rebound"),
        ):
            for mode,phase,key,label in (("hour","moving","restoreHeap","restore"),
                                         ("hour","idle","heap","idle after churn"),
                                         ("stress","motion","heap","motion")):
                rows=fixture(mode)
                cohort=[r for r in rows if r["phase"]==phase and r["n"]]
                if phase=="idle":
                    cohort=cohort[1::2]
                for i,r in enumerate(cohort):
                    r[key]["usedSize"]=series(i)
                if key=="heap":
                    rows[-1]["heap"]=cohort[-1]["heap"].copy()
                with self.assertRaisesRegex(SystemExit,label+f"[^)]*{reason}"):
                    validate(rows)

    def test_collection_at_final_checkpoint(self):
        for mode,phase,key,label in (("hour","moving","restoreHeap","restore"),
                                     ("hour","idle","heap","idle after churn"),
                                     ("stress","motion","heap","motion")):
            for start in (0,35):
                rows=fixture(mode)
                cohort=[r for r in rows if r["phase"]==phase and r["n"]]
                if phase=="idle":
                    cohort=cohort[1::2]
                for i,r in enumerate(cohort[:-1]):
                    r[key]["usedSize"]+=100*max(0,i-start)
                with self.assertRaisesRegex(SystemExit,label+f"[^)]*recurring growth"):
                    validate(rows)

    def test_noisy_final_window(self):
        rows=fixture("hour")
        for r,delta in zip(rows[1:-1:4][-10:],[0,1,2,3,4,5,4,6,7,6]):
            r["restoreHeap"]["usedSize"]+=delta
        with self.assertRaisesRegex(SystemExit,"restore.*recurring growth"):
            validate(rows)

    def test_short_phase_collection(self):
        for phase in ("cancel","loss","mount","resize"):
            for step,offsets in ((4096,[0,1,1,1,2,2,2,3,3,0]),
                                 (1024,[9,0,1,2,3,4,5,6,7,0]),
                                 (100,[0,1,2,3,4,5,4,6,7,0]),
                                 (100,[0,0,0,0,0,1,1,1,1,0]),
                                 (0,[0]*10)):
                rows=fixture("stress")
                cohort=[r for r in rows if r["phase"]==phase and r["n"]]
                for r,delta in zip(cohort,offsets,strict=True):
                    r["heap"]["usedSize"]+=step*delta
                if max(offsets)>1:
                    with self.assertRaisesRegex(SystemExit,phase+"[^)]*recurring growth"):
                        validate(rows)
                else:
                    validate(rows)

    def motion_rows(self):
        rows=fixture("stress")
        rows=rows[:1]+rows[-1:]
        for r in rows:
            r["mode"]="motion"
        for rate in [30,60,120,"irregular","stall"]:
            events=[rows[-2]["time"]+50]
            for i in range(1,900 if rate==120 else 500):
                gap=([7,31,20,9][(i-1)%4] if rate=="irregular" else
                     1000/(60 if rate=="stall" else rate))
                events.append(events[-1]+gap+(250 if rate=="stall" and i==180 else 0))
            samples=[t+5 for t in events]
            if rate=="stall":
                # 150 + 149 active intervals, plus late pre-gap draw, gap and drain.
                idx=[*[round(i*178/150) for i in range(151)],179,
                     *[180+round(i*318/149) for i in range(150)],499]
                samples=[samples[i] for i in idx]
            baseline=rows[-2]["draws"]
            rows.insert(-1,dict(rows[0],phase="wheel",hz=rate,n=len(events),events=events,
                 times=[samples,[],[]],baseline=baseline,uploadsBefore=27,uploadDelta=0,
                 draws=[baseline[0]+len(samples),2,2],time=samples[-1]+20))
        rows[-1].update(time=rows[-2]["time"]+20,draws=rows[-2]["draws"],created=3,uploads=27)
        return rows

    def test_stall_boundary(self):
        rows=self.motion_rows()
        samples,events=rows[-2]["times"][0],rows[-2]["events"]
        with self.assertRaisesRegex(SystemExit,"insufficient intervals"):
            validate(rows)
        samples[151]=events[179]-1
        validate(rows)

    def test_stall_service(self):
        rows=self.motion_rows()
        samples,events=rows[-2]["times"][0],rows[-2]["events"]
        events[1::2]=events[::2]
        with self.assertRaisesRegex(AssertionError,"non-increasing input"):
            validate(rows)
        for before,after in [(40,160),(-160,5)]:
            rows=self.motion_rows()
            samples,events=rows[-2]["times"][0],rows[-2]["events"]
            samples[151]=events[179]+before
            samples[152]=events[180]+after
            for i in range(150,-1,-1):
                samples[i]=min(samples[i],samples[i+1]-10)
            for i in range(153,len(samples)):
                samples[i]=max(samples[i],samples[i-1]+10)
            with self.assertRaisesRegex(AssertionError,"stall boundary service gap"):
                validate(rows)

    def test_invalid_clock_origin(self):
        for field,value in (("time",False),("timeOrigin",True),("timeOrigin",float("inf"))):
            rows=fixture("stress")
            for r in rows if field=="timeOrigin" else rows[:1]:
                r[field]=value
            with self.assertRaises(AssertionError):
                validate(rows)
        rows=self.motion_rows()
        rows[-2]["times"][0][151]=rows[-2]["events"][179]-1
        for r in rows:
            r["time"]-=1051
            if r["phase"]=="wheel":
                r["events"]=[t-1051 for t in r["events"]]
                r["times"][0]=[t-1051 for t in r["times"][0]]
        with self.assertRaisesRegex(AssertionError,"invalid performance clock"):
            validate(rows)

    def test_growth(self):
        for mode,start in (("hour",2),("hour",3),("stress",2)):
            rows=fixture(mode)
            for row in rows[start:]:
                row["dom"]["jsEventListeners"]+=1
            with self.assertRaisesRegex(SystemExit,"above start"):
                validate(rows)
        rows=fixture("stress")
        for i,row in enumerate(rows):
            row["heap"]["usedSize"]+=180*i
        with self.assertRaisesRegex(SystemExit,"above start.*usedSize"):
            validate(rows)
        rows=fixture("stress")
        for row in rows:
            if (row["phase"]=="scene" and row["n"]>=600) or row["phase"] in ("motion","complete"):
                row["wasm"]+=65536
        with self.assertRaisesRegex(SystemExit,"scene.*capacity increased"):
            validate(rows)
        rows=fixture("hour")
        rows[3]["heap"]["usedSize"]*=3
        with self.assertRaisesRegex(SystemExit,"peak"):
            validate(rows)

    def test_cadence(self):
        rows=fixture("hour")
        rows[1].update(maxGapMs=33.31,lastActionMs=14999)
        with self.assertRaisesRegex(AssertionError,"impossible last action"):
            validate(rows)
        rows=fixture("hour")
        rows[1]["actions"]=300
        with self.assertRaisesRegex(AssertionError,"impossible action cadence"):
            validate(rows)
        for field in ("maxGapMs","drainMs"):
            rows=fixture("hour")
            rows[1][field]=500
            with self.assertRaisesRegex(AssertionError,"stall"):
                validate(rows)
        rows=fixture("hour")
        for i,row in enumerate(rows[1:123],1):
            row.update(time=1000+i*29900,elapsed=i*29900,activeMs=29800)
        rows=rows[:123]+[rows[-1]]
        rows[-1].update(time=rows[-2]["time"]+50,draws=rows[-2]["draws"].copy())
        with self.assertRaisesRegex(AssertionError,"60 complete cycles"):
            validate(rows)
        rows=fixture("hour")
        for r in rows[1:]:
            r["draws"][0]-=112
            if "afterRestore" in r and r["n"]>1:
                r["afterRestore"][0]-=112
        with self.assertRaisesRegex(SystemExit,"camera submission count"):
            validate(rows)
        rows=fixture("hour")
        for i,row in enumerate(rows[1:-1],1):
            row["time"]+=i*5000
            row["elapsed"]+=i*5000
        rows[-1]["time"]=rows[-2]["time"]+50
        with self.assertRaisesRegex(SystemExit,"activity fraction"):
            validate(rows)
        rows=fixture("stress")
        rows[2]["time"]=rows[1]["time"]+1
        with self.assertRaisesRegex(SystemExit,"batch cadence"):
            validate(rows)


if __name__=="__main__":
    unittest.main()
