# Fixture attribution and changes

Both files represent **one third-party receipt**, independently acquired from a public dataset for this experiment. They are not photographs owned by the experiment authors and were not copied from preexisting application receipt fixtures.

**Source:** Francisco Cruz and Mauro Castelli, *Dataset of invoices and receipts including annotation of relevant fields*, published 21 March 2022. DOI [10.5281/zenodo.6371710](https://doi.org/10.5281/zenodo.6371710), [Zenodo record](https://zenodo.org/records/6371710). The dataset metadata identifies [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/) as its licence.

Original archive member: `1_Images.zip` → `1_Images/20210428_182435.jpg`. Recorded archive MD5: `5109286806b96db32da7d6206051ee61`.

| File | Changes | SHA256 |
| --- | --- | --- |
| `pt01-original.jpg` |Unchanged dataset JPEG, 3000×4000 |`c0471787f9aaf60286732c7c1b7a27d9aa0017d819c29292ad589f03548381c4` |
| `pt01-app.jpeg` |Actual Android FlutterImageCompress 2.5.1 / common 1.1.1; JPEG quality 50, minWidth 1000, minHeight 1000; default rotation handling; resulting 1000×1333 image |`ae5d8c8f2d80bd8a535d6cc1c8340d4385ef3ed39b6d6365f6e7ab18022cbb60` |

The derivative was resized and re-encoded, without content replacement or host image editing. The Android compressor call took 975 ms in its recorded debug-emulator observation; that is separate from recognition/conversion timing. Keep this attribution, licence link and change notice with redistributed copies. No endorsement by the dataset creators is implied.

The source images contain the public dataset's receipt text. Additional raw OCR or native model JSON is intentionally not included in the handoff. Machine-readable dimensions, byte sizes, provenance and hashes are in [manifest.json](manifest.json).
