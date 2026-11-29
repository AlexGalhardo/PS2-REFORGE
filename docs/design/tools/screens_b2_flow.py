"""Simple-flow screens of the REFORGEON launcher (EPIC-030 TASK-594): first run, drop and identify,
choose a folder, build, stop, cancelled, failed, finished and offline."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from copy_b2 import T  # noqa: E402
from screens_b2_common import (GUEST_PS2, build_row, card, checking_panel, dialog_actions, dialog_panel, disclosure,  # noqa: E402
                               flow_content, found_panel, heading, main_area, new_screen, notice, overlay, sidebar,
                               running_step_time, step_head, target_row)
from tokens import SPACE  # noqa: E402

STEPS = [T[f"step.{i}"] for i in range(1, 7)]
LOG = [
    "[build] step 1 of 6: reading the disc files",
    "[build] step 2 of 6: finding the main program",
    "[build] step 3 of 6: converting the program",
    "[build] error: the converter stopped (code 1)",
]


def disc_widget(ctx, col, disc):
    if disc in ("empty", "focus", "over", "wrong", "hover", "disabled"):
        state = {"empty": "Default", "focus": "Focus", "over": "DragOver", "wrong": "WrongType", "hover": "Hover",
                 "disabled": "Disabled"}[disc]
        z = ctx.inst("DropZone", col, {"State": state})
        if ctx.small:
            # A shorter zone at 1280 by 720, so the whole flow stays in view.
            ctx.b.set(z, height=ctx.sz("drop-zone-height") - SPACE["12"])
    elif disc == "checking":
        checking_panel(ctx, col)
    elif disc == "found":
        found_panel(ctx, col)


def folder_widget(ctx, col, folder):
    state = {"empty": "Empty", "filled": "Filled", "error": "Error", "focus": "Focus", "disabled": "Disabled"}[folder]
    ctx.inst("PathField", col, {"State": state})


def home_screen(ctx, name, x, disc="empty", folder="empty", build="Disabled", reason=None, first=False,
                after_disc=None, after_folder=None, after_build=None, target_open=False, offline=False, top_notice=None, build_label=None, tools_ready=True):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home", tools_ready=tools_ready, offline=offline)
    col = flow_content(ctx, main_area(ctx, win))
    if first:
        heading(ctx, col, T["home.welcome"], T["home.welcome_text"])
    else:
        # At 1280 by 720 the lead line goes: the three numbered steps say the same thing.
        heading(ctx, col, T["home.title"], None if ctx.small else T["home.lead"])
    if top_notice:
        top_notice(col)
    s1 = step_head(ctx, col, 1, T["step.disc"], done=disc == "found")
    disc_widget(ctx, s1, disc)
    if after_disc:
        after_disc(s1)
    s2 = step_head(ctx, col, 2, T["step.folder"], done=folder == "filled")
    folder_widget(ctx, s2, folder)
    if after_folder:
        after_folder(s2)
    target_row(ctx, s2, target_open, focus=target_open)
    if target_open:
        picker(ctx, s2)
    s3 = step_head(ctx, col, 3, T["step.build"])
    build_row(ctx, s3, build, reason, build_label)
    if after_build:
        after_build(s3)
    disclosure(ctx, col, False)
    return root


def picker(ctx, col):
    """The target picker, opened in place under the Build for row."""
    p = card(ctx, col, "TargetPicker", pad=SPACE["4"], gap=SPACE["2"])
    ctx.text(p, T["target.title"], "label", "text/secondary", name="Title")
    ctx.inst("TargetOption", p, {"State": "Selected"}, sizingH="fill", texts={"Label": T["target.computer"], "Detail": T["target.computer_detail"]})
    ctx.inst("TargetOption", p, {"State": "Disabled"}, sizingH="fill", texts={"Label": T["target.android"], "Detail": T["target.android_detail"]})
    return p


# -- first run and the three steps ---------------------------------------------------------------------------

def f01_first_run(ctx, name, x):
    return home_screen(ctx, name, x, first=True, reason=T["build.reason"])


def f02_drag_over(ctx, name, x):
    return home_screen(ctx, name, x, disc="over", reason=T["build.reason"])


def f03_checking(ctx, name, x):
    return home_screen(ctx, name, x, disc="checking", reason=T["build.reason"])


def f04_found(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="empty", reason=T["build.reason_folder"])


def f05_ready(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="filled", build="Focus", reason=T["build.ready"])


def f06_invalid_file(ctx, name, x):
    return home_screen(ctx, name, x, disc="empty", reason=T["build.reason"],
                       after_disc=lambda c: notice(ctx, c, "Danger", T["invalid.title"], T["invalid.text"]))


def f07_unsupported(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="filled", reason=T["build.reason_disc"],
                       after_disc=lambda c: notice(ctx, c, "Danger", T["unsupported.title"], T["unsupported.text"],
                                                   [("Secondary", T["unsupported.action"], "Focus")]))


def f08_low_space(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="filled", reason=T["build.reason_space"],
                       after_folder=lambda c: notice(ctx, c, "Warning", T["space.title"], T["space.text"],
                                                     [("Secondary", T["space.action_folder"], "Default"),
                                                      ("Ghost", T["space.action_again"], "Default")]))


def f16_target_picker(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="filled", build="Default", reason=T["build.ready"], target_open=True)


# -- building ------------------------------------------------------------------------------------------------------

def build_screen(ctx, name, x, current=3, elapsed="4:12", overlay_stop=False):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home")
    col = flow_content(ctx, main_area(ctx, win))
    heading(ctx, col, T["building.title"])
    if not ctx.small:
        meta = ctx.frame(col, "Game", layout="horizontal", gap=SPACE["3"], cross="center")
        ctx.inst("ConsoleBadge", meta, {"Guest": GUEST_PS2, "Size": "md"})
        ctx.text(meta, T["found.name"], "body-strong", name="GameName")
    status = ctx.frame(col, "Status", layout="vertical", gap=SPACE["3"], sh="fill")
    top = ctx.frame(status, "Row", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    st = ctx.text(top, T["building.step"].format(n=current, name=STEPS[current - 1]), "lead-strong", name="Step")
    ctx.b.set(st, sizingH="fill")
    ctx.text(top, T["building.elapsed"].format(time=elapsed), "lead", "text/secondary", name="Elapsed")
    ctx.inst("ProgressBar", status, {"Kind": "Indeterminate"}, width=ctx.sz("flow-width"))
    steps = ctx.frame(col, "Steps", layout="vertical", gap=0, w=ctx.sz("flow-width"), sh="fixed", radius=12, stroke="border/subtle",
                      sw=1, fill="surface/default")
    for i in range(1, 7):
        s = "Done" if i < current else "Running" if i == current else "Waiting"
        ctx.inst("StepRow", steps, {"State": s}, texts={"Name": f"{i}. {STEPS[i - 1]}", "Time": "0:21" if s == "Done" else
                                                        running_step_time(elapsed, current - 1) if s == "Running" else "waiting"})
    foot = ctx.frame(col, "Foot", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    n = ctx.text(foot, T["building.note"], "body", "text/secondary", name="Note")
    ctx.b.set(n, sizingH="fill")
    ctx.inst("Button", foot, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["building.stop"]})
    if overlay_stop:
        ov = overlay(ctx, root)
        d = dialog_panel(ctx, ov, T["stop.title"])
        ctx.text(d, T["stop.title"], "h2", name="Title")
        ctx.text(d, T["stop.text"], "body", "text/secondary", name="Body", fill_w=True)
        dialog_actions(ctx, d, [("Secondary", T["stop.stop"], "Default"), ("Primary", T["stop.keep"], "Focus")])
    return root


def f09_building(ctx, name, x):
    return build_screen(ctx, name, x, 3, "4:12")


def f10_long_build(ctx, name, x):
    return build_screen(ctx, name, x, 5, "1:42:07")


def f11_stop_confirmation(ctx, name, x):
    return build_screen(ctx, name, x, 5, "1:42:07", overlay_stop=True)


# -- how it ends -------------------------------------------------------------------------------------------------------

def f12_cancelled(ctx, name, x):
    return home_screen(ctx, name, x, disc="found", folder="filled", build="Focus", reason=None, build_label=T["cancelled.action"],
                       after_folder=lambda c: notice(ctx, c, "Info", T["cancelled.title"], T["cancelled.text"]))


def game_header(ctx, col):
    head = ctx.frame(col, "Game", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    ctx.text(head, T["found.name"], "display", name="GameName")
    ctx.inst("ConsoleBadge", head, {"Guest": GUEST_PS2, "Size": "md"})


def result_screen(ctx, name, x, kind):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home")
    col = flow_content(ctx, main_area(ctx, win))
    game_header(ctx, col)
    if kind == "failed":
        notice(ctx, col, "Danger", T["failed.title"], T["failed.text"])
        row = ctx.frame(col, "Actions", layout="horizontal", gap=SPACE["3"], sh="fill", cross="center")
        ctx.inst("ButtonLarge", row, {"Variant": "Primary", "State": "Focus"}, texts={"Label": T["failed.retry"]})
        ctx.inst("Button", row, {"Variant": "Ghost", "State": "Default"}, texts={"Label": T["failed.copy"]})
        disclosure(ctx, col, True)
        det = card(ctx, col, "DetailsContent", pad=SPACE["4"], gap=SPACE["3"])
        ctx.text(det, T["details.code"] + ": RF-ENGINE-004", "mono", "text/secondary", name="Code")
        if not ctx.small:
            steps = ctx.frame(det, "Steps", layout="vertical", gap=0, sh="fill")
            for i in range(1, 7):
                s = "Done" if i < 3 else "Failed" if i == 3 else "Waiting"
                ctx.inst("StepRow", steps, {"State": s}, sizingH="fill", texts={"Name": f"{i}. {STEPS[i - 1]}", "Time": "0:21" if s == "Done" else
                                                                "stopped" if s == "Failed" else "waiting"})
        log = ctx.frame(det, "Log", layout="vertical", gap=2, pad=SPACE["3"], sh="fill", fill="surface/sunken", radius=8)
        for line in LOG[-(4 if not ctx.small else 2):]:
            ctx.text(log, line, "mono", "text/secondary", name="LogLine", fill_w=True)
    else:
        notice(ctx, col, "Success", T["finished.title"], T["finished.text"])
        info = card(ctx, col, "Result", pad=SPACE["5"], gap=SPACE["2"])
        for k, v in ((T["finished.saved"], "Documents\\Built games\\PS2-00004"), (T["finished.size"], "412 MB"),
                     (T["finished.time"], "6 min 12 s")):
            r = ctx.frame(info, f"KV/{k}", layout="horizontal", gap=SPACE["4"], sh="fill", cross="center")
            ctx.text(r, k, "body", "text/secondary", name="Key", w=96)
            ctx.text(r, v, "body-strong", name="Value", fill_w=True)
        ctx.text(col, T["finished.limits"], "body", "text/secondary", name="Limits", fill_w=True)
        row = ctx.frame(col, "Actions", layout="horizontal", gap=SPACE["3"], sh="fill", cross="center")
        ctx.inst("ButtonLarge", row, {"Variant": "Primary", "State": "Focus"}, texts={"Label": T["finished.start"]})
        ctx.inst("ButtonLarge", row, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["finished.open"]})
        ctx.inst("Button", row, {"Variant": "Ghost", "State": "Default"}, texts={"Label": T["finished.another"]})
        ctx.text(col, T["finished.start_note"], "caption", "text/secondary", name="StartNote", fill_w=True)
        disclosure(ctx, col, False)
    return root


def f13_failed(ctx, name, x):
    return result_screen(ctx, name, x, "failed")


def f14_finished(ctx, name, x):
    return result_screen(ctx, name, x, "finished")


def f15_offline(ctx, name, x):
    root = home_screen(ctx, name, x, disc="found", folder="filled", build="Default", reason=T["build.ready"], offline=True, tools_ready=False)
    ov = overlay(ctx, root)
    d = dialog_panel(ctx, ov, T["offline.title"])
    ctx.text(d, T["offline.title"], "h2", name="Title")
    ctx.text(d, T["offline.text"], "body", "text/secondary", name="Body", fill_w=True)
    dialog_actions(ctx, d, [("Primary", T["offline.ok"], "Focus")])
    return root


def f17_unavailable(ctx, name, x):
    return home_screen(ctx, name, x, disc="disabled", folder="disabled", reason=T["build.reason_unavailable"],
                       top_notice=lambda c: notice(ctx, c, "Info", T["unavailable.title"], T["unavailable.text"]))


def f18_saving(ctx, name, x):
    root, win = new_screen(ctx, name, x)
    sidebar(ctx, win, "Home")
    col = flow_content(ctx, main_area(ctx, win))
    heading(ctx, col, T["saving.title"])
    status = ctx.frame(col, "Status", layout="vertical", gap=SPACE["3"], sh="fill")
    top = ctx.frame(status, "Row", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    st = ctx.text(top, T["saving.line"].format(done="180 MB", total="412 MB"), "lead-strong", name="Line")
    ctx.b.set(st, sizingH="fill")
    ctx.text(top, T["building.elapsed"].format(time="0:41"), "lead", "text/secondary", name="Elapsed")
    pb = ctx.inst("ProgressBar", status, {"Kind": "Determinate"}, width=ctx.sz("flow-width"))
    ctx.b.override(pb, {"Fill": {"width": round(ctx.sz("flow-width") * 180 / 412)}})
    foot = ctx.frame(col, "Foot", layout="horizontal", gap=SPACE["4"], cross="center", sh="fill")
    n = ctx.text(foot, T["saving.note"], "body", "text/secondary", name="Note")
    ctx.b.set(n, sizingH="fill")
    ctx.inst("Button", foot, {"Variant": "Secondary", "State": "Default"}, texts={"Label": T["building.stop"]})
    return root


SCREENS = [
    ("F01", "First run", f01_first_run),
    ("F02", "Drag over", f02_drag_over),
    ("F03", "Checking the disc", f03_checking),
    ("F04", "Disc found, choose a folder", f04_found),
    ("F05", "Ready to build", f05_ready),
    ("F06", "File cannot be used", f06_invalid_file),
    ("F07", "Game cannot be built", f07_unsupported),
    ("F08", "Not enough free space", f08_low_space),
    ("F09", "Building", f09_building),
    ("F10", "Building, long", f10_long_build),
    ("F11", "Stop the build", f11_stop_confirmation),
    ("F12", "Stopped", f12_cancelled),
    ("F13", "Build failed", f13_failed),
    ("F14", "Build finished", f14_finished),
    ("F15", "Offline", f15_offline),
    ("F16", "Target picker", f16_target_picker),
    ("F17", "Not available on this computer", f17_unavailable),
    ("F18", "Saving to your folder", f18_saving),
]
