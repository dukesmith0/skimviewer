"""Checks the kernel against the generated models' known answers, and against bad input.

    python benchmarks/kernel_check.py [path/to/skimview-kernel.exe]
"""
import json, re, shutil, subprocess, sys, tempfile, unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "benchmarks/generated"
KERNEL = ROOT / "target/kernel/skimview-kernel.exe"
LARGE = {"plate_5000_holes.step", "screws_10000.step", "bodies_1000_unique.step"}


TRIANGLES = """ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }'));
ENDSEC;
DATA;
#2=APPLICATION_CONTEXT('managed model based 3d engineering');
#3=SHAPE_DEFINITION_REPRESENTATION(#4,#10);
#4=PRODUCT_DEFINITION_SHAPE('','',#5);
#5=PRODUCT_DEFINITION('design','',#6,#9);
#6=PRODUCT_DEFINITION_FORMATION('','',#7);
#7=PRODUCT('t','t','',(#8));
#8=PRODUCT_CONTEXT('',#2,'mechanical');
#9=PRODUCT_DEFINITION_CONTEXT('part definition',#2,'design');
#10=TESSELLATED_SHAPE_REPRESENTATION('',(#11),#20);
#11=TESSELLATED_SOLID('',(#100,#101,#102,#103),$);
#20=(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#24)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#21,#22,#23)) REPRESENTATION_CONTEXT('',''));
#21=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#22=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));
#23=(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT());
#24=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#21,'distance_accuracy_value','');
#90=COORDINATES_LIST('',4,POINTS);
FACES
ENDSEC;
END-ISO-10303-21;
"""


def bench(file, *args):
    return subprocess.run([KERNEL, "bench", file, *args], capture_output=True, timeout=60)


def size(envelope):
    return [high - low for low, high in zip(*envelope)]


class KnownAnswers(unittest.TestCase):
    def test_generated_models(self):
        answers = {n: a for n, a in json.loads((MODELS / "expected.json").read_text()).items() if n not in LARGE}
        with ThreadPoolExecutor(6) as pool:
            for options in (["--repair", "light"], ["--repair", "full"], ["--preview", "--threads", "1"]):
                runs = pool.map(lambda name: bench(MODELS / name, *options), answers)
                self.check(answers, options, runs)

    def check(self, answers, options, runs):
        for (name, want), run in zip(answers.items(), runs, strict=True):
            with self.subTest(name, options=options):
                self.assertEqual(run.returncode, 0, run.stderr)
                got = json.loads(run.stdout)
                self.assertEqual(got["failed_faces"], 0)
                self.assertGreater(got["triangles"], 0)
                for key in ("bodies", "unique_bodies", "faces"):
                    if key in want:
                        self.assertEqual(got[key], want[key], key)
                for g, w in zip(size(got["envelope"]), want["envelope_mm"], strict=True):
                    self.assertAlmostEqual(g, w, delta=1e-6)


    def test_solid_made_of_triangles_only(self):
        """AP242 files can hold ready-made triangles instead of exact surfaces."""
        points = [(0, 0, 0), (10, 0, 0), (0, 20, 0), (0, 0, 30)]
        faces = [(1, 3, 2), (1, 2, 4), (1, 4, 3), (2, 3, 4)]
        lines = [f"#{100 + i}=TRIANGULATED_FACE('',#90,4,(),$,(),({t}));" for i, t in enumerate(faces)]
        text = TRIANGLES.replace("FACES", "\n".join(lines)).replace("POINTS", str(tuple(tuple(map(float, p)) for p in points)))
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        (folder / "triangles.step").write_text(text)
        for options in ([], ["--preview", "--threads", "1"]):
            with self.subTest(options=options):
                run = bench(folder / "triangles.step", *options)
                self.assertEqual(run.returncode, 0, run.stderr)
                got = json.loads(run.stdout)
                self.assertEqual((got["bodies"], got["faces"], got["failed_faces"], got["triangles"]), (1, 4, 0, 4))
                self.assertEqual(size(got["envelope"]), [10, 20, 30])


    def changed_block(self, *changes, extra=""):
        """block.step with some of its lines replaced."""
        text = (MODELS / "block.step").read_text()
        for old, new in changes:
            self.assertEqual(text.count(old), 1, old)
            text = text.replace(old, new)
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        file = folder / "changed.step"
        file.write_text(text.replace("ENDSEC;\nEND-ISO", extra + "ENDSEC;\nEND-ISO"))
        run = bench(file)
        self.assertEqual(run.returncode, 0, run.stderr)
        return json.loads(run.stdout)

    def test_a_face_that_cannot_be_read_counts_as_failed(self):
        got = self.changed_block(("#17 = ADVANCED_FACE('',(#18),#32,.F.);", "#17 = ADVANCED_FACE('',(#18),#9000,.F.);"),
                                 extra="#9000 = BOUNDED_SURFACE('');\n")
        self.assertEqual((got["faces"], got["failed_faces"]), (6, 1))

    def test_an_edge_without_a_curve_does_not_lose_the_rest(self):
        got = self.changed_block(("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,$,.T.);"))
        self.assertEqual((got["bodies"], got["faces"], got["failed_faces"]), (1, 6, 2))

    def test_parts_placed_as_mapped_items(self):
        """Another way to write an assembly: the parent's own shape repeats the part, and the relations carry no place."""
        got = self.changed_block(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9004 = PRODUCT_DEFINITION_SHAPE('','',#9003);
#9005 = SHAPE_DEFINITION_REPRESENTATION(#9004,#9006);
#9006 = SHAPE_REPRESENTATION('',(#9010,#9011),#345);
#9007 = REPRESENTATION_MAP(#11,#10);
#9010 = MAPPED_ITEM('',#9007,#9020);
#9011 = MAPPED_ITEM('',#9007,#9021);
#9020 = AXIS2_PLACEMENT_3D('',#9022,#9024,#9025);
#9021 = AXIS2_PLACEMENT_3D('',#9023,#9024,#9025);
#9022 = CARTESIAN_POINT('',(100.,0.,0.));
#9023 = CARTESIAN_POINT('',(200.,0.,0.));
#9024 = DIRECTION('',(0.,0.,1.));
#9025 = DIRECTION('',(1.,0.,0.));
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#5,$);
#9031 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#9003,#5,$);
""")
        self.assertEqual((got["bodies"], got["unique_bodies"]), (2, 1))
        for g, w in zip(sum(got["envelope"], []), (95, -10, -15, 205, 10, 15), strict=True):
            self.assertAlmostEqual(g, w, delta=1e-6)

    def test_parts_without_a_place_are_mentioned(self):
        got = self.changed_block(extra="""#9001 = PRODUCT('top','top','',(#8));
#9002 = PRODUCT_DEFINITION_FORMATION('','',#9001);
#9003 = PRODUCT_DEFINITION('design','',#9002,#9);
#9030 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#9003,#5,$);
""")
        self.assertEqual((got["bodies"], got["unplaced_parts"]), (1, 1))

    def test_preview_survives_faces_without_a_size(self):
        """Before repair, faces can be empty or endless. The owner's file is not in git, so skip without it."""
        file = ROOT / "benchmarks/speed/KR600_R2830-4.stp"
        if not file.exists():
            self.skipTest(f"{file} is not here")
        run = bench(file, "--preview")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertLessEqual(json.loads(run.stdout)["failed_faces"], 10)


class BadInput(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)

    def assert_clean_error(self, path):
        run = bench(path)
        self.assertEqual(run.returncode, 2, run)
        self.assertEqual(run.stdout, b"")
        self.assertIn(b"error:", run.stderr)

    def test_missing_empty_and_not_step(self):
        self.assert_clean_error(self.dir / "missing.step")
        for name, data in {"empty.step": b"", "text.step": b"hello\n" * 100, "binary.step": bytes(range(256)) * 50}.items():
            (self.dir / name).write_bytes(data)
            with self.subTest(name):
                self.assert_clean_error(self.dir / name)

    def test_truncated(self):
        whole = (MODELS / "nested_boxes.step").read_bytes()
        for percent in (10, 50, 90, 99):
            with self.subTest(percent):
                path = self.dir / "cut.step"
                path.write_bytes(whole[: len(whole) * percent // 100])
                self.assert_clean_error(path)

    def test_unicode_and_spaces_in_path(self):
        path = self.dir / "Teil größe 部品.step"
        shutil.copy(MODELS / "block.step", path)
        self.assertEqual(bench(path).returncode, 0)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        KERNEL = Path(sys.argv.pop(1)).resolve()
    unittest.main()
