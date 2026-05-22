import React, { createContext, useContext } from 'react';
import type { DataProvider } from './DataProvider';
import { createRestProvider } from './RestDataProvider';

const defaultProvider = createRestProvider() as DataProvider;

const DataProviderContext = createContext<DataProvider>(defaultProvider);

export function useDataProvider(): DataProvider {
  return useContext(DataProviderContext);
}

export function DataProviderRoot({ provider, children }: { provider?: DataProvider; children: React.ReactNode }) {
  return (
    <DataProviderContext.Provider value={provider ?? defaultProvider}>
      {children}
    </DataProviderContext.Provider>
  );
}
