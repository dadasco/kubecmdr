"""Regenerate the optional web face from locked cosmic-text 0.19.0 using fonttools 4.61.1."""

from hashlib import sha256
from pathlib import Path
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

source = Path(sys.argv[1])
if sha256(source.read_bytes()).hexdigest() != "4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf":
    raise ValueError("Expected cosmic-text 0.19.0 fonts/InterVariable.ttf")

face = TTFont(source, recalcTimestamp=False)
instantiateVariableFont(face, {"opsz": 14, "wght": 650}, inplace=True)
options = subset.Options()
options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 8, 9, 11, 12, 13, 14]
subset_face = subset.Subsetter(options)
subset_face.populate(unicodes=range(32, 256))
subset_face.subset(face)
names = {
    1: "Connections Sans",
    2: "SemiBold",
    3: "ConnectionsSans-SemiBold-4.001",
    4: "Connections Sans SemiBold",
    6: "ConnectionsSans-SemiBold",
}
for name in face["name"].names:
    if name.nameID in names:
        name.string = names[name.nameID].encode(name.getEncoding())
face.save(Path(__file__).with_name("ConnectionsSans-SemiBold.ttf"))
