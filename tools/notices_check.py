"""Does the license list notice what is missing?    python tools/notices_check.py"""
import unittest
import notices


class Notices(unittest.TestCase):
    def test_everything_we_ship_has_a_license(self):
        entries = notices.entries()
        text = notices.write(entries)
        names = {e.name for e in entries}
        self.assertLessEqual({"occt", "mimalloc", "egui", "accesskit", "windows"}, names)
        self.assertNotIn("winresource", names, "it only runs while building")
        self.assertNotIn("freeimage", names, "it has holes that nobody closes")
        for words in ("GNU LESSER GENERAL PUBLIC LICENSE", "Open CASCADE exception", "The Chromium Authors", "Microsoft Corporation, Daan Leijen", "Emil Ernerfeldt", "https://github.com/Open-Cascade-SAS/OCCT"):
            self.assertIn(words, text)

    def test_a_dll_that_nobody_knows(self):
        with self.assertRaisesRegex(SystemExit, "unknown.dll"):
            notices.libraries(["TKernel.dll", "unknown.dll"])

    def test_something_without_a_text(self):
        with self.assertRaisesRegex(SystemExit, "no license text: nameless 1.0"):
            notices.write([notices.Entry("nameless", "1.0", "MIT", [])])

    def test_the_same_text_is_there_once(self):
        text = notices.write([notices.Entry("a", "1", "MIT", ["Do what\n you like"]), notices.Entry("b", "2", "MIT", ["Do what you  like"])])
        self.assertEqual(text.count("Do what"), 1)
        self.assertIn("a 1, b 2", text)


if __name__ == "__main__":
    unittest.main()
