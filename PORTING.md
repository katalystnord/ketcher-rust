# What is ported

Compared with Ketcher 3.23.0-rc.1.

| Area | State |
|---|---|
| Atoms, bonds, chains, rings, charges, stereo bonds | done |
| Periodic table, extended table, atom lists | done |
| Atom and bond properties, query features, custom queries | done |
| Selecting (rectangle, lasso, whole structures, which Ketcher calls fragment selection), moving, rotating, flipping, joining | done |
| Template library, functional groups, salts and solvents | done, saving your own included: the Save window keeps the drawing under a name of your choosing, with the atom new copies are placed by and the bond they are joined along picked by clicking the structure; it comes back in the first tab under User Templates |
| S-groups, data groups, abbreviations | done |
| R-groups, logic, attachment points | done |
| Reactions: arrows, multi-tailed arrows, plus, mapping, auto-mapping | done |
| Enhanced stereochemistry | done |
| Text, shapes, images | done |
| KET, Molfile V2000, RXN V2000, SDF | read and written here |
| Molfile V3000, RDF, SMILES, SMARTS, InChI, CML, CDX, CDXML | through Indigo |
| SVG and PNG | written here |
| Layout, clean up, aromatize, CIP, hydrogens, check, calculated values | through Indigo |
| Settings, ACS preset | done, including saving and loading a settings file with Ketcher's own names |
| Haptic bonds | done: the bond tool with Ketcher's rules for what may be joined, attachment groups made and removed from the menu, selected and moved as one, the question before a deletion that breaks one up, KET files, and molfiles the way Ketcher writes them |
| Macromolecules: monomer library, drawing, placing, bonds, selecting, moving, copying | done |
| HELM, sequences, FASTA, IDT, AxoLabs, BILN | through Indigo |
| Snake layout | done, double strands lined up, side chains read after the chain they leave; their bonds go around the monomers in the same lanes as in Ketcher (checked against its own code on 6,000 random layouts) |
| Create Monomer | done, modification types included (free text, with the library's own offered, at most five); and a monomer of your own can be opened again from its card and changed; and nucleotide presets, whose base, sugar and phosphate are marked in the picture |
| Sequence layout, typing sequences | done: letters, counters, modifications, strand pairs, caret, RNA/DNA/peptide typing |
| Antisense strands | done, through the canvas menu |
| RNA builder | presets of a sugar, a base and a phosphate; saved to the library |
| Macromolecules: calculated properties | done through Indigo: formula, mass, isoelectric point, extinction coefficient, hydrophobicity, melting temperature and monomer counts |
| Expanding monomers to atoms | done: Indigo works out where the atoms go, the canvas draws them as one molecule, and folding them away needs no engine; or a few at a time from the canvas menu, where their neighbors make room as in Ketcher; Remove Grouping turns them into plain atoms |
| 3D viewer | works: turn, zoom, lines, balls and sticks, licorice; Apply keeps the new shape |
| Structure recognition from images | not in Ketcher Desktop either: Ketcher needs a server for it |
| Highlighting atoms and bonds in color | done, from the canvas menu; as in Ketcher the colors are not saved |
| Opening the structures in a PowerPoint file | done: pick one of its ChemDraw structures from a list, as in Ketcher |
| Macromolecules: Modify Amino Acids | done, from the canvas menu |
| Macromolecules: Arrange as a Ring | done, from the top bar, the canvas menu and Shift+Alt+C |
| Macromolecules: the ruler for the length of rows | done |
| Macromolecules: other attachment points for a bond that is there | done, from the canvas menu |
| Sequence layout: Establish and Remove Hydrogen Bonds | done, from the canvas menu |
| Sequence layout: Modify in RNA Builder | done |
| Sequence layout: editing both strands in sync | done for typing, deleting and the RNA builder; the caret goes in either strand, and Space, minus and Enter break one |
| Sequence layout: replacing the selected letters by a monomer or preset of the library | done; with nothing selected it goes in at the caret |
| RNA presets: edit, duplicate and delete from the library's menu | done, with the phosphate on either side |
| RNA presets: the filter by where the phosphate is | done |
| Editing one monomer, or all of its kind, on the canvas | done, from the canvas menu; so is making one new monomer out of several that are bonded |
| Languages other than English | not in Ketcher Desktop either: Ketcher leaves them out unless it is built with a switch, and it is not |

# What is not in Ketcher

- **3D Optimization.** A button in the top bar gives a flat drawing a shape in
  space (`core/src/shape.rs`): springs for bonds, angles and planes, atoms that
  push each other away, and the handedness that the wedges say. It is for looking
  at, not for energies. Sugars and lone six-membered rings are shown as chairs are
  drawn, a sugar with its ring O at the back right. Other molecules stay as they were
  drawn, tilted a little if that keeps labels apart. A Fischer projection loses its H
  atoms and the names at its ends first. Afterwards the Turn in 3D tool
  (under the hand) turns molecules on the canvas. Depth then says the handedness
  and the wedges go, except where the drawing leaves some centers open: there
  the others keep wedges, the open ones get a wavy bond, and the picture stays flat,
  because Indigo misreads wedges between atoms that have depth. Wedges at double
  bonds and aromatic rings (allenes, biaryls) are refused. At most 150 atoms.
  An atom of a ring counts as open only if there is a second one that it can be cis or
  trans to; bridgeheads with one possible form, as in norbornane, get that form.
- **Haworth projections.** The button beside it draws furanoses and pyranoses that
  way, with the rings of disaccharides and longer chains linked up. The front of such a
  ring is drawn heavy. That is not written to files, but follows from the depth,
  so other programs show thin lines there.
  Drawn H atoms on the ring are left out, unless wedges tell its handedness.
- **Open chains.** Two more buttons draw a single sugar as a chain: as a zigzag like
  Ketcher's own chain sugars, or as a Fischer projection, with CHO at the top and
  the H atoms shown (`core/src/shape/chain.rs`). A ring opens if its first carbon has a
  free OH. In a Fischer projection depth says the handedness (what is to the
  left and right is in front), so that files keep it without wedges;
  Indigo and RDKit both read that. A zigzag that is drawn already keeps its side;
  others have C2 on the right, as most of Ketcher's. The Haworth button closes a chain again, to a
  six-membered ring if it is an aldose that can, else to a five-membered one. The
  chain does not say whether the new center is alpha or beta: it gets a wavy bond.
- **Stereocenters after Clean Up and added hydrogens.** Indigo flattens structures
  with depth there and puts no wedges instead, which loses or changes the centers.
  They are compared after every such step (`core/src/shape/keep.rs`), and get their
  depth or wedges back.
  Clean Up does not go to Indigo for Haworth and Fischer projections, which
  would get crooked there: they are drawn again as what they are.
- **Chemical names.** Structure from Name (Ctrl+Shift+N) offers names while one is
  typed (`app/data/hints.txt`, the best known first) and shows the structure; arrows
  choose, Tab goes on from one, Enter takes it. A pasted name works as well. Calculated Values names each
  molecule, and salts as a whole. The names are made and read by the crate nazuchem
  (`app/src/names.rs`), which knows systematic names and many old ones;
  `app/data/everyday-names.tsv` adds others, such as aspirin and THF. A name is shown
  only if it reads back as the same molecule, or with a note if it cannot be read.
  It gets `rac-` or `rel-` if all centers are in one such group. Molecules of more
  than 512 atoms, most metal complexes and fullerenes get no name. Of polymers only
  names such as poly(ethylene) are read, not polystyrene.
- **Words are kept from Indigo.** It reads "aspirin" as SMILES, and crashes on some
  others, such as `18-crown-6`. What has a word in it that no SMILES has, or a ring
  that is opened and not closed, is refused before it gets there.
- **Perspective drawings.** The chairs among Ketcher's templates are flat pictures
  whose wedges only make the front edge heavy. All these buttons read a ring with such an
  edge by what is above and below it. Indigo reads those wedges as stereo bonds, so
  SMILES made from the template itself are wrong at some centers.
- **Repeating units with brackets on the bonds.** The button under the S-group
  one takes two clicks, on the bonds the brackets are to cut, and makes an SRU
  polymer group of what is between them. Its brackets are round, square or curly, black,
  and stand across the chain on those two bonds. Clicking a bracket with the tool
  gives it the tool's shape, and dragging it takes it to another bond. A click on the n
  with a selection tool opens the usual S-group window. Molfiles keep the shape in their own field for it (`SBT`, which has no curly ones, so those become square), and
  through that V3000 and ChemDraw files get it. In KET files it is
  written the way Indigo does from 1.52 on (`brackets`); Ketcher 3.23 passes over it
  and shows the group like any other SRU polymer. S-groups made the usual way look as they do in Ketcher.
- **Ions of a repeating unit.** An ion next to an opposite charge in a unit joins the
  unit, whether it was there before the brackets or comes later, and in the same step
  to undo. "Next to" is within one and a half bond lengths, and an ion that lies nearer
  to a charge elsewhere stays out. Files are opened as they are; the rule applies from
  the first change on. Pointing at brackets lights up all that is in them.
- **What a polymer weighs.** Indigo refuses to weigh repeating units, so for a
  polymer Calculated Values shows the end groups, each unit, and the weight of the
  chain for a number of units. Typing a weight gives the number. Ends drawn as `*`
  weigh nothing. Ions that belong to no chain are named as not counted.
- **Keys over an atom.** `T` and `5` to `8` hang a ring on it (over a bond they fuse
  one to it), and `G` adds two methyls. `Enter` opens a small window to type what it
  is: an element with its charge, `OH` or `NH2`, or a group such as `Ph` or `Boc`.
- **Writing out units.** The menu of the brackets, or of the n, puts a chain of so
  many units in place of one, up to 200.
- **Moving by keys.** Without a selection the arrow keys go from the atom or bond
  under the pointer to the next one. `Shift+Enter` gives an atom the label that was
  given last.
- **Bond level or upright.** The menu of a bond turns its molecule until it is.
- **Curved arrows that hold on.** An end of a curved arrow that is near an atom, or
  the middle of a bond, goes along when that is moved, turned or laid out. Files say
  nothing about it; it is worked out from the places. Indigo makes curved arrows
  straight, so it does not get those that are held.
- **ChemSketch files.** `.sk2` files open: structures, delocalized rings, labels with
  a structure as folded groups, brackets with an n as repeating units, texts, lines
  and arrows. Embedded objects are left out, and the program says so. Colors and line
  widths are not taken over. There is no public description of the format; the reader
  was written from what 182 files have in them. No file from between 2003 and 2018 was
  at hand.
- **Align.** The menu of a selection puts whole molecules, arrows and texts in line,
  or at even distances.
- **Journal styles.** Settings have those of RSC, Wiley, Thieme and Nature next to ACS,
  and a larger one for slides with the sizes of BondSmith's.
- **Labels of folded groups.** The counts in a formula are lowered, and its first atom is
  at the end of the bond: a group on the left of a ring reads O₂N or EtO₂C, where
  Ketcher writes NO2 and CO2Et on either side. Names that are not formulas, such as Boc
  or TBDMS, stay as they are. The labels are not bold, as
  journals ask. Only the drawing differs; files keep the name as it was.
- **Blue.** Buttons, highlights and the logo have the blues of GridForge where
  Ketcher has teal and green.
- **Short bonds.** The styles of journals have short bonds and large letters.
  The window starts zoomed in, so that they are as long as usual on the screen.
  Bonds come closer to letters before they vanish, a charge that would cover a
  bond goes above or below its atom, and charges and counts are smaller.
- **Opening a group** leaves the rest of the structure where it is. Ketcher moves
  it, which stretches bonds to groups from its own library.
- **PDF.** Save writes a page of the size of the drawing, as lines and letters.
