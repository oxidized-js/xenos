import {readFile, writeFile, mkdir} from 'node:fs/promises'
import {join, resolve} from 'node:path'
import sharp from 'sharp'
import toIco from 'to-ico'

const INPUT_SVG = resolve('./assets/logo.svg')
const OUT_DIR = resolve('icons')

const SIZES = [
    {name: 'favicon-16x16.png', size: 16},
    {name: 'favicon-32x32.png', size: 32},
    {name: 'apple-touch-icon.png', size: 180},
    {name: 'icon-192.png', size: 192},
    {name: 'logo-github-512.png', size: 512},
    {name: 'logo-hires-1024.png', size: 1024},
];

const generate = async () => {
    await mkdir(OUT_DIR, {recursive: true})
    const svgBuffer = await readFile(INPUT_SVG)

    // Render high-DPI PNGs (density: 300 keeps blur filters and curves crisp)
    for (const {name, size} of SIZES) {
        await sharp(svgBuffer, {density: 300})
            .resize(size, size)
            .png()
            .toFile(join(OUT_DIR, name))
        console.log(`✓ Generated ${name}`)
    }

    // Bundle 16x16 and 32x32 PNGs into a single favicon.ico
    const icoBuffers = await Promise.all([
        readFile(join(OUT_DIR, 'favicon-16x16.png')),
        readFile(join(OUT_DIR, 'favicon-32x32.png')),
    ]);
    const ico = await toIco(icoBuffers);
    await writeFile(join(OUT_DIR, 'favicon.ico'), ico);
    console.log('✓ Generated favicon.ico')
}

generate().catch(console.error)
