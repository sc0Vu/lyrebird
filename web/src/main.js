import init, { transpile, targets } from '../pkg/lyrebird_wasm.js';

const SAMPLE = `export default class sample extends Exchange {
    async fetchTicker (symbol: string, params = {}) {
        await this.loadMarkets ();
        const market = this.market (symbol);
        const request = {
            'symbol': market['id'],
        };
        const response = await this.publicGetTicker (this.extend (request, params));
        return this.parseTicker (response, market);
    }
}
`;

const input = document.getElementById('input');
const outputs = document.getElementById('outputs');
const diagnostics = document.getElementById('diagnostics');
const picker = document.getElementById('targets');

await init();

for (const name of targets()) {
  const label = document.createElement('label');
  const box = Object.assign(document.createElement('input'), { type: 'checkbox', value: name, checked: true });
  box.addEventListener('change', run);
  label.append(box, ` ${name}`);
  picker.append(label);
}

function run() {
  const selected = [...picker.querySelectorAll('input:checked')].map((b) => b.value);
  const errors = [];
  outputs.replaceChildren();
  for (const target of selected) {
    const title = document.createElement('h2');
    title.textContent = target;
    const pre = document.createElement('pre');
    pre.className = 'code';
    try {
      pre.textContent = transpile(input.value, target);
    } catch (e) {
      errors.push(String(e.message ?? e));
    }
    outputs.append(title, pre);
  }
  diagnostics.textContent = [...new Set(errors)].join('\n');
}

let timer;
input.addEventListener('input', () => {
  clearTimeout(timer);
  timer = setTimeout(run, 150);
});

document.getElementById('file').addEventListener('change', async (e) => {
  const file = e.target.files[0];
  if (file) {
    input.value = await file.text();
    run();
  }
});

input.value = SAMPLE;
run();
