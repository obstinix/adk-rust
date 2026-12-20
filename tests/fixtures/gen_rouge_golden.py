"""Regenerates rouge_golden.json: Porter stems and ROUGE-1 scores from the
Python packages ADK's `response_match_score` uses.

    python -m venv .venv && .venv/bin/pip install nltk==3.10.4 rouge-score==0.1.2
    .venv/bin/python tests/fixtures/gen_rouge_golden.py   # from the repo root

The tokenizer below restates ADK Python's `_UnicodeAwareTokenizer`
(src/google/adk/evaluation/final_response_match_v1.py).
"""

import glob
import json
import re
import unicodedata

from nltk.stem.porter import PorterStemmer
from rouge_score import rouge_scorer, tokenizers


def is_cjk(c):
    o = ord(c)
    return 0x4E00 <= o <= 0x9FFF or 0x3040 <= o <= 0x309F or 0x30A0 <= o <= 0x30FF or 0xAC00 <= o <= 0xD7AF


def is_non_spaced(c):
    o = ord(c)
    return 0x0E00 <= o <= 0x0E7F or 0x0E80 <= o <= 0x0EFF or 0x1780 <= o <= 0x17FF or 0x1000 <= o <= 0x109F


def is_word(c):
    return c.isalnum() or unicodedata.category(c).startswith("M")


class AdkTokenizer:
    def __init__(self):
        self.default = tokenizers.DefaultTokenizer(use_stemmer=True)

    def tokenize(self, text):
        text = unicodedata.normalize("NFKC", text).lower()
        chars = []
        for ch in text:
            if not is_word(ch):
                chars.append(" ")
            elif is_cjk(ch):
                chars.extend([" ", ch, " "])
            elif is_non_spaced(ch):
                if unicodedata.category(ch).startswith("M"):
                    chars.append(ch)
                else:
                    chars.extend([" ", ch])
            else:
                if ch.isalnum() and chars and is_non_spaced(chars[-1]):
                    chars.append(" ")
                chars.append(ch)
        tokens = []
        for word in "".join(chars).split():
            tokens.extend(self.default.tokenize(word) if word.isascii() else [word])
        return tokens


EXTRA_WORDS = """caresses ponies ties caress cats feed agreed disabled matting mating
meeting milling messing meetings happy sky skies dying lying tying news innings outings
cannings howe proceed exceed succeed relational conditional rational valenci hesitanci
digitizer conformabli radicalli differentli vileli analogousli vietnamization predication
operator feudalism decisiveness hopefulness callousness formaliti sensitiviti sensibiliti
triplicate formative formalize electriciti electrical hopeful goodness revival allowance
inference airliner gyroscopic adjustable defensible irritant replacement adjustment
dependent adoption homologou communism activate angulariti homologous effective bowdlerize
probate rate cease controll roll generously fully archaeology hopefully trolling filing
failing falling hissing fizzed hopping tanned bled troubled sized conflated plastered
motoring sing yelling yelped ied lied died spied cried flies agreements bye byes aye ayes
ayer yyy ays""".split()

PAIRS = [
    ("device_2 is now turned off.", "device_2 is now turned off."),
    ("The device has been turned off.", "device_2 is now turned off."),
    ("The Living Room is 22 degrees Celsius.", "It is 22°C in the living room right now."),
    ("Paris is the capital of France.", "The capital of France is Paris."),
    ("I can't help with that.", "The weather in Paris is sunny and 21 degrees."),
    ("", "Something"),
    ("Something", ""),
    ("Running runners ran quickly; they were running!", "The runner runs quickly."),
    ("東京は日本の首都です。", "日本の首都は東京です。"),
    ("สวัสดีครับ ยินดีต้อนรับ", "สวัสดีค่ะ ยินดีต้อนรับ"),
    ("Café crème, s'il vous plaît", "cafe creme s'il vous plait"),
    ("ｆｕｌｌｗｉｄｔｈ ＴＥＸＴ", "fullwidth text"),
    ("The generalization of relational databases", "Generalizations of relations in databases"),
    ("Hopefully the controllers will be adjusted", "The controller adjusts hopefully"),
    ("मेरा नाम राम है", "मेरा नाम श्याम है"),
    ("Order #A-1234 shipped on 2026-12-20.", "Your order A1234 shipped on 2026 12 20"),
]


def main():
    text = ""
    for path in ["README.md", "docs/research/m0-research-report.md", "CHANGELOG.md",
                 "CONTRIBUTING.md"] + glob.glob("src/**/*.rs", recursive=True):
        with open(path, encoding="utf-8") as f:
            text += f.read().lower() + " "
    words = sorted(set(re.findall(r"[a-z]+", text)) | set(EXTRA_WORDS))
    stemmer = PorterStemmer()
    tokenizer = AdkTokenizer()
    scorer = rouge_scorer.RougeScorer(["rouge1"], tokenizer=tokenizer)
    golden = {
        "stems": [[w, stemmer.stem(w)] for w in words],
        "rouge": [[c, r, scorer.score(r, c)["rouge1"].fmeasure, tokenizer.tokenize(c)]
                  for c, r in PAIRS],
    }
    with open("tests/fixtures/rouge_golden.json", "w", encoding="utf-8") as f:
        json.dump(golden, f, ensure_ascii=False, indent=0)


if __name__ == "__main__":
    main()
