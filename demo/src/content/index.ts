// Everything in the world, as data: one registry per kind of thing. Code outside this folder asks the
// registries about a thing (`tile(g).liquid`, `prop(d)?.solid`, `biome(id)`); it never matches on an id.
export * from './ids';
export * from './tiles';
export * from './props';
export * from './biomes';
export * from './items';
export * from './creatures';
export * from './places';
export * from './names';
