"""Validate two independently composited windows with a synthetic caption."""
from pathlib import Path
from PIL import Image
import shutil
import time


def verify_split_views(act, wait_for_windows, frames: Path, house_prefix, stage_prefix, source_id):
    def read(prefix, revision, filename=None):
        path = frames / f'{prefix}-{revision}.png'
        end = time.monotonic() + 15
        while True:
            try:
                with Image.open(path) as picture:
                    result = picture.convert('RGB')
                if filename:
                    shutil.copyfile(path, frames.parent / filename)
                return result
            except (OSError, ValueError):
                if time.monotonic() >= end:
                    raise
                time.sleep(.025)

    def obj(key, x, y, w, h, content):
        return dict(id=key, name=key, visible=True, rotation=0,
                    rect=dict(x=x, y=y, width=w, height=h), content=content)

    title = "Добро пожаловать"
    ink = [255, 255, 255, 255]
    def text(string, size=105):
        return dict(kind="text", text=dict(text=string, font_family="DejaVu Sans",
                    font_size=size, color=ink, bold=True, italic=False, align="left",
                    line_height=1.1, spans=[], fit="down"))

    def block(fill):
        return dict(kind="shape", shape="rectangle", fill=fill,
                    stroke=[0, 0, 0, 0], stroke_width=0)

    slide = dict(id="opening", name="Welcome", width=1920, height=1080,
                 group="Intro", transition_ms=0, background=[20, 25, 59, 255], notes="",
                 objects=[
                     obj("card", 180, 365, 1560, 350, block([71, 62, 218, 255])),
                     obj("marker", 180, 365, 18, 350, block([126, 219, 235, 255])),
                     obj("title", 275, 375, 1390, 330, text(title)),
                 ])
    timer = dict(id="segment", name="Segment Countdown", duration_seconds=300,
                 remaining_seconds=300, running=False)
    act(dict(type='set_timer', timer=timer))
    rev = act(dict(type='take', presentation_name='Welcome', slide=slide, next=None))
    wait_for_windows(rev, 4)
    house = read(house_prefix, rev, 'audience.png')
    stage = read(stage_prefix, rev, 'stage.png')
    # Differences in art, projected text, timer, clock and the video countdown.
    assert house.getpixel((7, 7)) == (20, 25, 59)
    assert house.getpixel((105, 218))[2] > 175
    assert min(house.crop((122, 205, 865, 358)).getextrema()[0][1:]) > 235
    assert stage.getpixel((7, 7)) == (0, 0, 0)
    assert stage.crop((0, 8, 1000, 256)).getextrema()[0][1] > 230
    assert max(x[1] for x in stage.crop((0, 271, 999, 438)).getextrema()) < 30
    for x, y in [(15, 290), (355, 635), (682, 969)]:
        rgb = stage.crop((x, 465, y, 544))
        assert rgb.getextrema()[0][1] > 155
    digits = stage.crop((22, 460, 320, 545))
    samples = digits.get_flattened_data() if hasattr(digits, "get_flattened_data") else digits.getdata()
    assert any(r > 163 and 56 < g < 169 and b < 68 for r, g, b in samples)
    # A numeric readback from /state alone misses stale last frames. The
    # running timer must generate an independent end frame for Stage while
    # every Audience pixel, including the background layer, stays unchanged.
    def timer_image(rev, name):
        wait_for_windows(rev,4)
        frame=read(stage_prefix,rev,name)
        assert read(house_prefix,rev).tobytes()==house.tobytes()
        assert frame.crop((0,0,1000,263)).tobytes()==stage.crop((0,0,1000,263)).tobytes()
        return frame.crop((22,460,320,545))
    start=act(dict(type='set_timer',timer=dict(timer,duration_seconds=1.5,remaining_seconds=1.5,running=True)))
    initial=timer_image(start,'timer-active.png')
    stopped=timer_image(start+1,'timer-ended.png')
    assert stopped.tobytes()!=initial.tobytes()
    over=act(dict(type='set_timer',timer=dict(timer,duration_seconds=1.5,remaining_seconds=-2.5,
                                           timing=dict(phase='active',allow_overrun=True))))
    late=timer_image(over,'timer-overrun.png')
    samples=late.get_flattened_data() if hasattr(late,'get_flattened_data') else late.getdata()
    assert sum(r>200 and g<120 and b<120 for r,g,b in samples)>25
    reset=act(dict(type='set_timer',timer=timer))
    assert timer_image(reset,'timer-reset.png').tobytes()==digits.tobytes()
    # Temporarily change only the Audience layer. Wait for the *end* of the
    # transition. The Stage continues to show real text from that same cue.
    def route(visible):
        return act(dict(type="apply_look", look=dict(id="one", name="Look",
                   transition_ms=180, screens={source_id: dict(layers={"slide":visible})})))

    hidden = route(False)
    wait_for_windows(hidden, 4)
    assert max(c[1] for c in read(house_prefix, hidden).getextrema()) < 12
    assert read(stage_prefix, hidden).crop((0, 0, 1000, 260)).getextrema()[0][1] > 230
    shown = route(True)
    wait_for_windows(shown, 4)
    assert read(house_prefix, shown).getpixel((105, 218))[2] > 175
    alert = act(dict(type="set_stage_message", text="Приготовьтесь"))
    wait_for_windows(alert, 4)
    assert read(stage_prefix, alert).getpixel((44, 335))[0] > 100
    assert read(house_prefix, alert).tobytes() == house.tobytes()
    act(dict(type="set_stage_message", text=""))
    return dict(revision=rev, title=title, audience='audience.png', stage='stage.png',
                look_isolation=True, stage_message_isolation=True, timers_and_clock=True, timer_completed=True, timer_reset=True, overrun_red=True)

