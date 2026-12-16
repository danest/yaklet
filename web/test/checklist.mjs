import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const q={action:"add",channel:main,title:"Confirm replacement",assignee:b.hello.user_id};
const [item]=await call("checklist",q,a);
assert.equal(item.assignee,b.hello.user_id);
assert.equal(await status("checklist",{...q,channel:hidden}),404);
assert.equal(await status("checklist",{...q,channel:hidden},a),400);
assert.equal(await status("checklist",{...q,id:item.id,action:"remove"}),403);
const [done]=await call("checklist",{channel:main,id:item.id,action:"check",done:true});
assert.equal(done.done,1);
assert.deepEqual(await call("checklist",{channel:main,action:"list"},a),[done]);
assert.deepEqual(await call("checklist",{channel:main,id:item.id,action:"remove"},a),[]);

console.log("checklist checks passed");
}finally{await dispose()}
