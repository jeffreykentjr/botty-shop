# Preparing the modular kit

Both supplier revisions are CC0. The source URLs, SHA-256 hashes, named mesh selections and transforms are in assemblies.json. To rebuild the prepared parts with Blender 5.2.5, run from the repository root:

    blender -b --factory-startup --python-exit-code 1 -P kit/supplier/build.py -- kit/supplier/source --out target/prepared --record target/assemblies.json

Compare the three production sources against kit/parts. The fourth export is a fault injection. Kit preparation bakes authoring transforms and gives each wheel a hub-local origin.
