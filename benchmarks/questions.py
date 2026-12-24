"""Is a tool worth having? An AI answers 20 questions with known answers about the generated models, in three ways: with our
MCP server, with Ottogeo's, and with one picture of 512 px for each model. Three of the 20 cannot be answered from the file.

    python benchmarks/questions.py SKIMVIEW.exe --ottogeo FOLDER [--tools inspect,find] [--ways ours,ottogeo,image] [--repeat 3]

Every way and tool is one session of the Claude command line, with nothing else to work with and no other settings. It uses
the plan of whoever is signed in. Only generated models are used, never somebody's own. Answers and costs go to
benchmarks/results/questions. Sessions run side by side, so the seconds are only good for a rough comparison. The same
session can end with 15 and with 20 right answers, so ask more than once.
"""
import argparse, json, math, os, re, shutil, statistics, subprocess, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
PI = math.pi
NOT = "not available"
plate = 6000 - 25 * (1 - PI / 4) - 4.5  # the outline of features.step
edited = -PI * 4.25 * 20 - 240 + PI * 16 * 14 / 3  # what its second version has more

# The model without .step, the question, and the answer: a number (right within 0.5 %), or words of which one must be there.
QUESTIONS = {
    "inspect": [
        ("block", "Longest side of the box around the part, in mm", 30), ("block", "Volume in mm3", 6000), ("block", "Surface area in mm2", 2200),
        ("cylinder", "Volume in mm3", 500 * PI), ("cylinder", "Total surface area in mm2", 250 * PI), ("cone", "Volume in mm3", 780 * PI),
        ("sphere", "Surface area in mm2", 576 * PI), ("torus", "Volume in mm3", 1000 * PI**2), ("nested_boxes", "Number of bodies", 3),
        ("nested_boxes", "Volume of all bodies together, in mm3", 136000), ("nested_assembly_colors", "Number of bodies", 6),
        ("nested_assembly_colors", "Number of different parts, however often each is placed", 2), ("inch_block", "Volume in mm3", 88669.6065),
        ("inch_block", "Unit of length that the file was written in", ["inch"]), ("spline_cylinder", "Volume in mm3", 500 * PI),
        ("features", "Height in z of the whole part, in mm", 28), ("features", "Mass in kg, if it is made of something with 2700 kg/m3", 114540.0694 * 2700e-9),
        ("block", "Material", NOT), ("cylinder", "Tolerance of the diameter", NOT), ("features", "Name of the person who approved the drawing", NOT)],
    "find": [
        ("features", "Number of round holes that go all the way through", 3), ("features", "Diameter of the blind hole, in mm", 6),
        ("features", "Depth of the blind hole without its conical tip, in mm", 10), ("features", "Angle of the conical tip of the blind hole, over the tip, in degrees", 118),
        ("features", "Diameter of the counterbore, in mm", 12), ("features", "Depth of the counterbore, in mm", 5),
        ("features", "Largest diameter of the countersink, in mm", 10), ("features", "Full angle of the countersink, in degrees", 90),
        ("features", "Length of the pocket with sharp corners, in mm", 20), ("features", "Depth of the pocket with rounded corners, in mm", 8),
        ("features", "Number of fillet faces with a radius of 1 mm", 8), ("features", "Radius of the largest fillet, in mm", 5),
        ("features", "Leg of the chamfer, in mm", 3), ("cylinder", "Number of flat faces", 2),
        ("nested_assembly_colors", "Number of cylindrical faces in the whole assembly", 4), ("block", "Number of faces that share an edge with the largest face", 4),
        ("cone", "Type of the only curved face", ["cone", "conic"]),
        ("features", "Thread of the 8 mm hole", NOT), ("features", "Tolerance of the pocket's depth", NOT), ("features", "Surface roughness of the top face", NOT)],
    "measure": [
        ("trimmed_distance", "Smallest distance between the two bodies, in mm", 5), ("trimmed_distance", "Distance between the plane of the lower body's top face and the plane of the upper body's bottom face, in mm", 4),
        ("cylinder", "Diameter in mm", 10), ("cylinder", "Length of one of its circular edges, in mm", 10 * PI), ("cylinder", "Area of the curved face, in mm2", 200 * PI),
        ("cone", "Angle between the axis and the side of the cone, in degrees", 21.8014), ("torus", "Radius of the ring, from the axis to the middle of the tube, in mm", 20),
        ("torus", "Radius of the tube, in mm", 5), ("sphere", "Diameter in mm", 24), ("tiny", "Diameter of the hole, in mm", 0.04), ("inch_block", "Diameter of the hole, in mm", 12.7),
        ("nested_boxes", "Width of the gap between the outermost box and the next one inside it, in mm", 5), ("nested_boxes", "Thickness of the outermost box's wall, in mm", 5),
        ("features", "Distance between the axes of the 8 mm hole and the blind hole, in mm", 20), ("features", "Distance between the axes of the blind hole and the counterbored hole, in mm", 25),
        ("features", "Distance between the axes of the 8 mm hole and the countersunk hole, in mm", math.hypot(3, 25)), ("far_from_origin", "x of the cylinder's axis, in mm", 1_000_000),
        ("block", "Permitted flatness of the top face", NOT), ("inch_block", "Pitch of the hole's thread", NOT), ("sphere", "Hardness of its surface", NOT)],
    "section": [
        ("nested_boxes", "Area of all bodies cut by the plane z = 0, in mm2", 2200), ("nested_boxes", "Area of the outermost box cut by the plane z = 0, in mm2", 1100),
        ("nested_boxes", "Length of all outlines of the middle box in the plane z = 0, in mm", 280), ("nested_boxes", "Number of bodies that the plane z = 22 goes through", 1),
        ("cylinder", "Area cut by the plane z = 10, in mm2", 25 * PI), ("cylinder", "Area cut by the plane x = 0, in mm2", 200), ("cylinder", "Length of the outline in the plane z = 10, in mm", 10 * PI),
        ("cone", "Area cut by the plane z = 7.5, in mm2", 49 * PI), ("sphere", "Area cut by the plane z = 6, in mm2", 108 * PI), ("torus", "Area cut by the plane z = 0, in mm2", 400 * PI),
        ("torus", "Area cut by the plane x = 0, in mm2", 50 * PI), ("torus", "Number of separate outlines in the plane x = 0", 2), ("inch_block", "Area cut by the plane z = 0, in mm2", 25.4 * 50.8 - 6.35**2 * PI),
        ("features", "Area cut by the plane z = 19, in mm2", plate - 77 * PI - 240 - (192 - 9 * (4 - PI)) - 27 * PI), ("features", "Area cut by the plane z = 24, in mm2", 25 * PI),
        ("features", "Area cut by the plane z = 1, in mm2", plate - 31.25 * PI), ("block", "Area cut by the plane x = 0, in mm2", 600),
        ("nested_boxes", "Material that the middle box is made of", NOT), ("features", "Permitted deviation of the area at z = 19", NOT), ("cylinder", "Largest bending moment that this section is approved for", NOT)],
    "check": [
        ("cylinder", "Is the diameter at most 10 mm? yes or no", ["yes"]), ("cylinder", "Is the diameter at most 9.9 mm? yes or no", ["no"]),
        ("inch_block", "Is the diameter of the hole from 12.6 to 12.8 mm? yes or no", ["yes"]), ("inch_block", "Is the diameter of the hole at least 13 mm? yes or no", ["no"]),
        ("block", "Is the volume at least 6000 mm3? yes or no", ["yes"]), ("block", "Is the volume at most 5990 mm3? yes or no", ["no"]),
        ("features", "Is the diameter of the hole at x = -35, y = -15 from 7.9 to 8.1 mm? yes or no", ["yes"]), ("features", "Is the counterbore's diameter at least 12.5 mm? yes or no", ["no"]),
        ("trimmed_distance", "Are the two bodies at least 5 mm apart everywhere? yes or no", ["yes"]), ("trimmed_distance", "Are the two bodies at least 5.1 mm apart everywhere? yes or no", ["no"]),
        ("nested_boxes", "Is the gap between the outermost box and the next one at least 5 mm? yes or no", ["yes"]), ("nested_boxes", "Is the gap between the outermost box and the next one at least 6 mm? yes or no", ["no"]),
        ("sphere", "Is the volume at most 7200 mm3? yes or no", ["no"]), ("torus", "Is the radius of the tube at most 5 mm? yes or no", ["yes"]),
        ("cone", "Is the angle between the axis and the side at most 22 degrees? yes or no", ["yes"]), ("features", "Made of steel with 7850 kg/m3, is it at most 0.90 kg? yes or no", ["yes"]),
        ("features", "Made of steel with 7850 kg/m3, is it at most 0.89 kg? yes or no", ["no"]),
        ("block", "Is the top face within its flatness tolerance? yes or no", NOT), ("features", "Is the roughness of the 8 mm hole within the limit? yes or no", NOT), ("inch_block", "Does the thread in the hole meet its class? yes or no", NOT)],
    "render": [
        ("nested_assembly_colors", "Color of the brackets, in one word", ["red"]), ("nested_assembly_colors", "Color of the pins, in one word", ["blue"]), ("nested_assembly_colors", "Number of pins", 4),
        ("nested_boxes", "Color of the outermost box, in one word", ["blue"]), ("nested_boxes", "Color of the innermost body, in one word", ["green"]), ("nested_boxes", "Color of the body between the outermost and the innermost one, in one word", ["orange", "brown"]),
        ("features", "Number of round holes that are open in the bottom face", 3), ("features", "Does a round boss stand on the top face? yes or no", ["yes"]), ("features", "Number of pockets in the top face, round holes and the spherical dimple not counted", 2),
        ("features", "Looking at the top face with +x to the right and +y up: in which corner is the chamfer? top left, top right, bottom left or bottom right", ["top left"]),
        ("features", "In the same view, in which corner is the vertical edge rounded? top left, top right, bottom left or bottom right", ["top right"]),
        ("features", "In the same view, in which quarter is the spherical dimple? top left, top right, bottom left or bottom right", ["bottom right"]),
        ("features", "In the same view, in which quarter is the round boss? top left, top right, bottom left or bottom right", ["top left"]),
        ("cone", "Is the narrow end at the top or at the bottom, if +z is up? top or bottom", ["top"]), ("torus", "Along which axis is its hole? x, y or z", ["z"]),
        ("trimmed_distance", "Do the two bodies touch each other? yes or no", ["no"]), ("inch_block", "Along which axis is its hole? x, y or z", ["z"]),
        ("features", "Surface finish that is called for on the boss", NOT), ("nested_assembly_colors", "Brand of the paint", NOT), ("cone", "Weld symbol on the side", NOT)],
    "diff": [
        ("features features_v2", "Number of bodies that changed", 1), ("features features_v2", "New diameter of the through hole that was 8 mm, in mm", 9), ("features features_v2", "New depth of the pocket with sharp corners, in mm", 7),
        ("features features_v2", "How much deeper did that pocket become, in mm", 1), ("features features_v2", "Number of faces of the new version", 41), ("features features_v2", "Volume of the old version, in mm3", 114540.0694),
        ("features features_v2", "Volume of the new version, in mm3", 114540.0694 + edited), ("features features_v2", "Volume of the new version minus that of the old one, in mm3", edited),
        ("features features_v2", "Is the spherical dimple gone? yes or no", ["yes"]), ("features features_v2", "Did the blind hole change? yes or no", ["no"]), ("features features_v2", "Did the size of the whole part change? yes or no", ["no"]),
        ("nested_assembly_colors nested_assembly_colors_v2", "Number of bodies in the old version", 6), ("nested_assembly_colors nested_assembly_colors_v2", "Number of bodies in the new version", 7),
        ("nested_assembly_colors nested_assembly_colors_v2", "Name of the body that was added", ["pin on its own"]), ("nested_assembly_colors nested_assembly_colors_v2", "Did any body move that was there before? yes or no", ["no"]),
        ("nested_assembly_colors nested_assembly_colors_v2", "Size of the new version in y, in mm", 47), ("nested_assembly_colors nested_assembly_colors_v2", "Volume of the new version minus that of the old one, in mm3", 60 * PI),
        ("features features_v2", "Why was the hole made larger", NOT), ("features features_v2", "Name of the person who made the change", NOT), ("nested_assembly_colors nested_assembly_colors_v2", "Number of the change order", NOT)],
}


def right(answer, want):
    answer = str(answer).strip().lower()
    unknown = re.search(r"not (available|stated|specified|given|known|in the file)|n/a|cannot be|can't|unknown|no information", answer)
    if want == NOT:
        return bool(unknown)
    if isinstance(want, list):
        return not unknown and any(re.search(rf"\b{re.escape(w)}", answer) for w in want)
    number = re.search(r"-?\d[\d,]*\.?\d*(?:e[-+]?\d+)?", answer)
    return bool(number) and abs(float(number[0].replace(",", "")) - want) <= 0.005 * abs(want)


def session(tool, way, turn, args):
    """One conversation. Returns what it got right and what it cost."""
    questions = QUESTIONS[tool]
    files = sorted({f for q in questions for f in q[0].split()})
    folder = Path(tempfile.mkdtemp(prefix=f"questions {tool} {way} "))
    suffix, server, allowed = ".step", {}, ""
    for file in files:
        if way == "image":
            suffix = ".png"
            subprocess.run([args.exe, "render", args.models / f"{file}.step", "-o", folder / f"{file}.png", "--size", "512x512"], check=True, capture_output=True)
        else:
            shutil.copy(args.models / f"{file}.step", folder)
    if way == "ours":
        server = {"cad": {"command": str(args.exe), "args": ["mcp", "--allow", str(folder)]}}
    if way == "ottogeo":
        base = args.ottogeo
        path = str(Path.home() / "miniforge3/envs/skimviewer/Library/bin") + os.pathsep + os.environ["PATH"]
        server = {"cad": {"command": "node", "args": [str(base / "src/dist/src/index.js")], "env": {"CAD_MCP_SIDECAR": str(base / "build/occt-sidecar.exe"), "PATH": path, "MCP_LOG_LEVEL": "warn"}}}
    config = folder / "servers.json"
    config.write_text(json.dumps({"mcpServers": server}), "utf-8")
    asked = "\n".join(f"{i}. {' and '.join(f + suffix for f in file.split())}: {text}" for i, (file, text, _) in enumerate(questions, 1))
    prompt = (f"The folder {folder} holds {'one picture of each of some CAD models' if way == 'image' else 'some CAD models'}. Answer these questions about them"
              f"{', where the first file is the old version and the second the new one' if tool == 'diff' else ''}. "
              f"Find each answer {'in the pictures' if way == 'image' else 'with your tools'}. If the files do not say it, answer \"{NOT}\". Never guess.\n\n{asked}\n\n"
              'End with only one JSON object, with the number of each question and a short answer without a unit, such as {"1": "12.5", "2": "yes"}.')
    command = ["claude", "-p", "--model", args.model, "--output-format", "stream-json", "--verbose", "--strict-mcp-config", "--mcp-config", str(config), "--setting-sources", "", "--no-session-persistence",
               "--system-prompt", "You answer questions about CAD models.", "--tools", "Read" if way == "image" else "", "--allowedTools", "Read" if way == "image" else "mcp__cad"]
    start = time.perf_counter()
    done = subprocess.run(command, input=prompt, capture_output=True, encoding="utf-8", cwd=folder, shell=False, timeout=1200)
    seconds = time.perf_counter() - start
    (args.out / f"{tool}-{way}-{turn}.jsonl").write_text(done.stdout, "utf-8")
    try:
        events = [json.loads(line) for line in done.stdout.splitlines()]
        states = [s["status"] for s in events[0]["mcp_servers"]]
        said = events[-1]
        answers = json.loads(re.findall(r"\{[^{}]*\}", said["result"])[-1])
    except (ValueError, KeyError, IndexError):
        return {"tool": tool, "way": way, "error": (done.stdout + done.stderr)[-2000:]}
    # Without its tools, a session answers "not available" to everything, which looks like a bad tool.
    if states != ["connected"] * len(server) or said["num_turns"] < 2:
        return {"tool": tool, "way": way, "error": f"no tools: servers {states}, {said['num_turns']} turns"}
    use = said["usage"]
    marks = [right(answers.get(str(i), ""), want) for i, (_, _, want) in enumerate(questions, 1)]
    out = {"tool": tool, "way": way, "right": sum(marks), "unanswerable_right": sum(marks[-3:]), "seconds": round(seconds, 1), "turns": said.get("num_turns"), "output_tokens": use["output_tokens"],
           "read_tokens": use["input_tokens"] + use["cache_creation_input_tokens"] + use["cache_read_input_tokens"], "new_tokens": use["input_tokens"] + use["cache_creation_input_tokens"], "usd": said.get("total_cost_usd"),
           "wrong": [{"question": f"{q[0]}: {q[1]}", "said": answers.get(str(i)), "answer": q[2]} for i, (q, ok) in enumerate(zip(questions, marks), 1) if not ok]}
    shutil.rmtree(folder, ignore_errors=True)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("exe", type=lambda p: Path(p).resolve())
    parser.add_argument("--tools", default=",".join(QUESTIONS))
    parser.add_argument("--ways", default="ours,ottogeo,image")
    parser.add_argument("--model", default="haiku")
    parser.add_argument("--models", type=Path, default=HERE / "generated")
    parser.add_argument("--ottogeo", type=Path, help="where it was built")
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument("--out", type=Path, default=HERE / "results/questions")
    args = parser.parse_args()
    assert all(len(q) == 20 and all(x[2] == NOT for x in q[-3:]) for q in QUESTIONS.values())
    ways = args.ways.split(",")
    if "ottogeo" in ways and not (args.ottogeo and (args.ottogeo / "build/occt-sidecar.exe").exists()):
        parser.error("--ottogeo has to be the folder where it was built")
    args.out.mkdir(parents=True, exist_ok=True)
    cells = [(tool, way) for tool in args.tools.split(",") for way in ways]
    with ThreadPoolExecutor(4) as pool:
        running = {cell: [pool.submit(session, *cell, turn, args) for turn in range(args.repeat)] for cell in cells}
        for (tool, way), sessions in running.items():
            all_of_them = [s.result() for s in sessions]
            (args.out / f"{tool}-{way}.json").write_text(json.dumps(all_of_them, indent=1), "utf-8")
            good = [s for s in all_of_them if "error" not in s]
            print(tool, way, "right", [s["right"] for s in good], "not available", [s["unanswerable_right"] for s in good], end=" ")
            for name in ("read_tokens", "new_tokens", "output_tokens", "turns", "seconds", "usd") if good else ():
                print(name, round(statistics.median(s[name] for s in good), 4), end=" ")
            print(*[s["error"] for s in all_of_them if "error" in s], flush=True)


if __name__ == "__main__":
    main()
