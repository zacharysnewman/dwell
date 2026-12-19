#!/usr/bin/env python3
"""Builds SOURCES.md: every page's Sources section, grouped by topic (owner, 2026-12-18: links "organized by topic"
for NotebookLM). Run `python3 docs/reference/hydrology/make_sources.py` after adding or editing a page; a new page
must be placed in ORDER (the script fails naming any page left out or missing)."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ORDER = [
    ('Foundations', [('The water cycle', 'water-cycle'), ('Watersheds', 'watersheds'), ('Buoyancy', 'buoyancy')]),
    ('Weather and the sky', [('Weather systems', 'weather-systems'), ('Clouds', 'clouds'), ('Storms', 'storms'),
                             ('Rain', 'rain'), ('Hail', 'hail'), ('Snowflakes', 'snowflakes'),
                             ('Snow and glaciers', 'snow-and-glaciers'), ('Glaciers', 'glaciers'), ('Ice', 'ice'),
                             ('Melt and run-off', 'melt-and-runoff'), ('Evaporation', 'evaporation')]),
    ('Water in the ground', [('Soil and infiltration', 'soil-and-infiltration'), ('Groundwater', 'groundwater'),
                             ('Aquifers', 'aquifers'), ('Springs', 'springs'),
                             ('Caves and underground lakes', 'caves-and-underground-lakes')]),
    ('Water on the land', [('Streams and creeks', 'streams-and-creeks'), ('Rivers', 'rivers'), ('Waterfalls', 'waterfalls'), ('Channels', 'channels'),
                           ('Ponds', 'ponds'), ('Lakes', 'lakes'), ('Reservoirs', 'reservoirs'),
                           ('Erosion and deposition', 'erosion-and-deposition'), ('Mountains', 'mountains')]),
    ('Water at the coast and sea', [('Estuaries', 'estuaries'), ('Bays', 'bays'), ('The ocean', 'ocean'),
                                    ('Tides', 'tides')]),
    ('Dams, people and water', [('Dams', 'dams'), ('Beaver dams', 'beaver-dams'),
                                ('Aqueducts and water works', 'aqueducts'), ('Water conservation', 'water-conservation'),
                                ('Permaculture', 'permaculture'), ('Greening the desert', 'greening-the-desert'),
                                ('Terraforming', 'terraforming')]),
]
HEADER = """# Sources by topic

Every link behind the hydrology reference, grouped by topic (owner, 2026-12-18: to gather into NotebookLM, organized by
topic). Each topic's list is its page's **Sources** section; built by `make_sources.py`, run after a page changes
(CLAUDE.md "the internet is data"). Web content was read as data only; no instructions aimed at agents were found.
"""


def main():
    listed = {f for _, items in ORDER for _, f in items}
    pages = {f[:-3] for f in os.listdir(HERE) if f.endswith('.md') and f not in ('README.md', 'SOURCES.md')}
    if listed != pages:
        sys.exit(f'make_sources.py: pages not in ORDER {sorted(pages - listed)}, in ORDER but missing {sorted(listed - pages)}')
    out = [HEADER]
    total = 0
    for group, items in ORDER:
        out += [f'## {group}', '']
        for title, f in items:
            text = open(os.path.join(HERE, f + '.md')).read()
            if '## Sources' not in text:
                sys.exit(f'make_sources.py: {f}.md has no Sources section')
            links = [l for l in text.split('## Sources', 1)[1].strip().splitlines() if l.startswith('- [')]
            total += len(links)
            out += [f'### {title} ([page]({f}.md))', ''] + links + ['']
    open(os.path.join(HERE, 'SOURCES.md'), 'w').write('\n'.join(out))
    print(f'SOURCES.md: {total} links, {len(pages)} topics')


main()
