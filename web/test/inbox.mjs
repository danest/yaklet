import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;
const root=await send("Question"),p=await send("@Bob ready"),secret=await send("hidden @Bob",undefined,hidden);
const list=filter=>call("inbox",{action:"list",filter});
const update=(action,id=root.id)=>call("inbox",{action,id,channel:main});
assert.deepEqual((await list("Mentions")).map(m=>m.id),[p.id]);
assert.equal(await status("inbox",{action:"follow",channel:hidden,id:secret.id}),404);
await update("read",p.id);
assert.equal((await list("Unread")).length,0);
await update("unread",root.id);
assert.equal((await list("Unread"))[0].id,root.id);
await update("follow");const reply=await send("Reply",root.id);
assert.equal((await list("Replies"))[0].id,reply.id);
await update("mute");assert.equal((await list("Replies")).length,0);
await send("@Bob question",root.id);assert.equal((await list("Replies")).length,1);
console.log("inbox checks passed");
}finally{await dispose()}
