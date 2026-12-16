/** Every island's own painters, by its name on the route. */

import { andamanScenery } from "./andaman";
import { galapagosScenery } from "./galapagos";
import { greatBritainScenery } from "./greatBritain";
import { greenlandScenery } from "./greenland";
import { hawaiiScenery } from "./hawaii";
import { icelandScenery } from "./iceland";
import { jamaicaScenery } from "./jamaica";
import { japanScenery } from "./japan";
import { komodoScenery } from "./komodo";
import { madagascarScenery } from "./madagascar";
import { maldivesScenery } from "./maldives";
import { manhattanScenery } from "./manhattan";
import { mauritiusScenery } from "./mauritius";
import { newZealandScenery } from "./newZealand";
import type { IslandScenery } from "./scenery";
import { singaporeScenery } from "./singapore";
import { paintNineArchBridge, paintSriLankaCoast, paintSriLankaSea, paintSriLankaTerrain } from "./sriLanka";
import { veniceScenery } from "./venice";

export const SCENERY: Record<string, IslandScenery> = {
  "Sri Lanka": {
    shallows: (canvas) => paintSriLankaSea(canvas),
    ground: paintSriLankaTerrain,
    bank: paintSriLankaCoast,
    landmark: (canvas, bounds) => {
      canvas.scale((bounds.right - bounds.left) / 126, (bounds.bottom - bounds.top) / 87);
      paintNineArchBridge(canvas);
    },
  },
  Maldives: maldivesScenery,
  Mauritius: mauritiusScenery,
  Madagascar: madagascarScenery,
  Venice: veniceScenery,
  "Great Britain": greatBritainScenery,
  Iceland: icelandScenery,
  Greenland: greenlandScenery,
  Manhattan: manhattanScenery,
  Jamaica: jamaicaScenery,
  "Galápagos": galapagosScenery,
  Hawaii: hawaiiScenery,
  "New Zealand": newZealandScenery,
  Japan: japanScenery,
  Komodo: komodoScenery,
  Singapore: singaporeScenery,
  Andaman: andamanScenery,
};
