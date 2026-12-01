import { afterEach, expect, it, vi } from 'vitest';

import { enablePush } from '../src/lib/push';
import { registerWorker } from '../src/lib/pwa';
import { api } from '../src/services/api-client';

vi.mock('../src/lib/pwa', () => ({
  isAppleMobile: () => false,
  isStandalone: () => false,
  registerWorker: vi.fn(),
  vapidBytes: () => new Uint8Array([1]),
}));
vi.mock('../src/services/api-client', () => ({ api: vi.fn() }));

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it.each([true, false])(
  'only unsubscribes a newly created device when server registration fails (existing: %s)',
  async (existing) => {
    vi.stubGlobal('isSecureContext', true);
    vi.stubGlobal('Notification', {
      permission: 'default',
      requestPermission: vi.fn().mockResolvedValue('granted'),
    });
    vi.stubGlobal('PushManager', function PushManager() {});
    Object.defineProperty(navigator, 'serviceWorker', { configurable: true, value: {} });
    const subscription = {
      endpoint: 'https://example.invalid',
      toJSON: () => ({ endpoint: 'https://example.invalid', keys: {} }),
      unsubscribe: vi.fn().mockResolvedValue(true),
    };
    vi.mocked(registerWorker).mockResolvedValue({
      pushManager: {
        getSubscription: vi.fn().mockResolvedValue(existing ? subscription : null),
        subscribe: vi.fn().mockResolvedValue(subscription),
      },
    } as unknown as ServiceWorkerRegistration);
    vi.mocked(api).mockRejectedValue(new Error('Device already linked'));
    await expect(enablePush('public-key')).rejects.toThrow('Device already linked');
    expect(subscription.unsubscribe).toHaveBeenCalledTimes(existing ? 0 : 1);
  },
);
