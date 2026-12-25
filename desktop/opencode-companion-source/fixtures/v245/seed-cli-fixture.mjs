import {resolve} from 'node:path';
import {Effect} from 'effect';
import {Credential} from '@opencode/core/credential';
import {Database} from '@opencode/core/database/database';
import {AppNodeBuilder} from '@opencode/core/effect/app-node-builder';
const dbPath=resolve(process.argv[2]);
const layer=AppNodeBuilder.build(Credential.node,[Database.node.replace(Database.configured({path:dbPath}))]);
await Effect.runPromise(Effect.gen(function*(){const credentials=yield* Credential.Service;yield* credentials.create({integrationID:'fixture-deepseek',value:{type:'key',key:'synthetic-key-do-not-log'},label:'Synthetic only'});yield* credentials.create({integrationID:'fixture-deepseek',value:{type:'key',key:'synthetic-INACTIVE-never-use'},label:'Synthetic inactive',activate:false});}).pipe(Effect.provide(layer)));
