import { create } from 'zustand';
import type { Subscription } from '../types';

interface SubscriptionState {
  subscriptions: Subscription[];
  loading: boolean;
  error: string | null;

  fetchSubscriptions: (dataProvider: any) => Promise<void>;
  addSubscription: (dataProvider: any, address: string, label?: string | null) => Promise<void>;
  removeSubscription: (dataProvider: any, id: string) => Promise<void>;
  refreshSubscription: (dataProvider: any, id: string) => Promise<void>;
}

export const useSubscriptionStore = create<SubscriptionState>((set) => ({
  subscriptions: [],
  loading: false,
  error: null,

  fetchSubscriptions: async (dp) => {
    set({ loading: true });
    try {
      const subs = await dp.listSubscriptions();
      set({ subscriptions: subs, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  addSubscription: async (dp, address, label) => {
    const sub = await dp.addSubscription(address, label);
    set((s) => ({ subscriptions: [...s.subscriptions, sub] }));
  },

  removeSubscription: async (dp, id) => {
    await dp.removeSubscription(id);
    set((s) => ({ subscriptions: s.subscriptions.filter((sub) => sub.id !== id) }));
  },

  refreshSubscription: async (dp, id) => {
    const sub = await dp.refreshSubscription(id);
    set((s) => ({
      subscriptions: s.subscriptions.map((e) => e.id === id ? sub : e),
    }));
  },
}));
