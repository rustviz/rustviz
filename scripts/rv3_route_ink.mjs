// Compare rendered alpha, including the gaps in a dashed stroke. Keep
// the actual font, viewBox and SVG styles. No producer conclusions.
import {createInterface} from 'node:readline';
import {withViewer} from './rv3_chromium.mjs';

async function contacts(svg, pairs) {
    const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
    const root = doc.documentElement;
    if (root.localName !== 'svg') throw Error('bad route SVG');
    const size = 320;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const context = canvas.getContext('2d', {willReadFrequently: true});
    root.querySelector('style').textContent +=
        '\nsvg {background: transparent !important} svg,svg * {visibility:hidden !important}' +
        '.route-selected, .route-selected * {visibility:visible !important}';
    root.setAttribute('width', size);
    root.setAttribute('height', size);
    const elements = new Map([...root.querySelectorAll('[data-rv-id]')].map(
        e => [e.getAttribute('data-rv-id'), e]));
    const xml = new XMLSerializer();
    async function alpha(id) {
        const node = elements.get(id);
        if (!node) throw Error('missing route target ' + id);
        node.classList.add('route-selected');
        const blob = new Blob([xml.serializeToString(root)], {type: 'image/svg+xml'});
        node.classList.remove('route-selected');
        const url = URL.createObjectURL(blob);
        try {
            const image = new Image();
            image.src = url;
            await image.decode();
            context.clearRect(0, 0, size, size);
            context.drawImage(image, 0, 0);
            return context.getImageData(0, 0, size, size).data;
        } finally {
            URL.revokeObjectURL(url);
        }
    }
    const areas = [];
    let previous, icons;
    for (const [x,y,a,b] of pairs) {
        if (a !== previous) {
            icons = new Map();
            previous = a;
        }
        const area = [];
        for (const mag of [1,8]) {
            const width = size/mag;
            root.setAttribute('viewBox', [x-width/2,y-width/2,width,width].join(' '));
            if (!icons.has(mag)) icons.set(mag, await alpha(a));
            const icon = icons.get(mag);
            const rail = await alpha(b);
            let both = 0;
            for (let i=3; i<icon.length; i+=4) {
                if (icon[i] >= 64 && rail[i] >= 64) ++both;
            }
            area.push(both / mag / mag);
        }
        areas.push(area);
    }
    return areas;
}

await withViewer(new URL('../rustviz-lib/src/helpers.js', import.meta.url), contacts, async evaluate => {
    for await (const line of createInterface({input:process.stdin})) {
        const request = JSON.parse(line);
        const result = await evaluate('contacts(...' + JSON.stringify(request) + ')');
        process.stdout.write(JSON.stringify(result) + '\n');
    }
});
