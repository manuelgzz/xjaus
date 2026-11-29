import { expect, it } from 'vitest';
import html from '../index.html?raw';
import main from './main.ts?raw';
it('restores via backend without exposing credentials or a manual persistence command', () => {
  expect(html).toContain('id="btn-login"');
  expect(html).not.toContain('id="manual-login"');
  expect(main).toContain('invoke<Status>("load_session")');
  expect(main).not.toMatch(/invoke(?:<[^>]+>)?\(['"]persist_session['"]/);
});
