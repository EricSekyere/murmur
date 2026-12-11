const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');

function loadCodeMode(status = { code_mode: false }) {
  const elements = {
    'code-mode-badge': { hidden: true, textContent: 'Code mode' },
    'dev-mode-badge': { hidden: false, textContent: 'DEV' },
  };
  const handlers = {};
  const context = vm.createContext({
    document: { getElementById: id => elements[id] ?? null },
    window: { addEventListener() {} },
    invoke: async () => status,
    listen: (name, handler) => {
      handlers[name] = handler;
      return Promise.resolve(() => {});
    },
  });
  const source = readFileSync(join(__dirname, '..', 'frontend', 'js', 'codemode.js'), 'utf8');
  vm.runInContext(source, context);
  return { elements, handlers };
}

test('the badges name the language of the last phrase', () => {
  const { elements, handlers } = loadCodeMode();
  handlers['code-language']({ payload: { label: 'PY', name: 'Python' } });
  assert.equal(elements['dev-mode-badge'].textContent, 'DEV · PY');
  assert.equal(elements['code-mode-badge'].textContent, 'Code mode · PY');

  handlers['code-language']({ payload: { label: null, name: null } });
  assert.equal(elements['dev-mode-badge'].textContent, 'DEV');
  assert.equal(elements['code-mode-badge'].textContent, 'Code mode');
});

test('code mode shows and hides its badge', async () => {
  const { elements, handlers } = loadCodeMode({ code_mode: true });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(elements['code-mode-badge'].hidden, false);

  handlers['code-mode-changed']({ payload: { active: false } });
  assert.equal(elements['code-mode-badge'].hidden, true);
});
