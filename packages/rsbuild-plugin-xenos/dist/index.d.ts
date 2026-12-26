import type { RsbuildPlugin } from "@rsbuild/core";
export interface XenosPluginOptions {
    clientEntry: string;
    clientPlugins?: RsbuildPlugin[];
    serverEntry: string;
    serverPlugins?: RsbuildPlugin[];
    serverPort: number;
    devPort: number;
    apiPrefix: string;
}
export declare const xenosPlugin: (options: XenosPluginOptions) => RsbuildPlugin;
