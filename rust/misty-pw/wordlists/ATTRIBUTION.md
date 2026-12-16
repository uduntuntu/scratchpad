# Wordlist attribution

## Finnish — Nykysuomen sanalista

Nykysuomen sanalista. Kotimaisten kielten keskus (Institute for the Languages of Finland).
Updated 30 April 2024; accessed 15 December 2026.
Source: https://kaino.kotus.fi/lataa/nykysuomensanalista2024.txt
Catalogue and attribution instructions:
https://kotus.fi/sanakirjat/kielitoimiston-sanakirja/nykysuomen-sana-aineistot/nykysuomen-sanalista/

Licence: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
The HTTP Last-Modified header for the downloaded file was 15 May 2024;
the update date above is the date stated by Kotus.

Modifications: extract the first TSV column (headwords), omit the header
and all entries not consisting solely of ASCII lowercase letters a–z,
sort lexicographically, deduplicate homonyms, and write one headword per
LF-terminated line. No transliteration or spelling changes.
104,743 source rows; 76,948 accepted rows; 76,520 unique headwords.

## English — Princeton WordNet 3.1

WordNet 3.1. Copyright 2011 by Princeton University. All rights reserved.
Source: https://wordnetcode.princeton.edu/wn3.1.dict.tar.gz
Accessed 15 December 2026.
See the upstream 3.1 licence in LICENSE-WordNet.txt and the project
licence page at https://wordnet.princeton.edu/license-and-commercial-use.

Modifications: extract the lemma column from index.noun, index.verb,
index.adj and index.adv (excluding the licence headers), retain only
single headwords of ASCII lowercase letters a–z, sort and deduplicate
across parts of speech, then write one headword per LF-terminated line.
No transliteration or spelling changes. 155,467 source index entries;
85,191 accepted entries; 77,568 unique headwords.

The licences of these derived lists are separate from the 0BSD licence
of the Rust code. Both lists are embedded in the executable byte for
byte. Their SHA3-512 fingerprints are fixed in the Rust source and in
WORDLISTS.sha3-512. Both are verified at process startup.
