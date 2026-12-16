import assert from "node:assert/strict";
import {api,path,worker,login,post,dispose} from "./worker-fixture.mjs";
try{
 const a=await login("Ana"),b=await login("Bob");
 const room=async (name,secret=false)=>(await post(path+"/channels",{name,private:secret},a.token)).id;
 const main=await room("inboxtest"),hidden=await room("secretroom",true);
 const send=(body,parent_id,channel_id=main)=>a.ask("message",{type:"send",body,parent_id,channel_id,client_id:crypto.randomUUID()});
 const call=(endpoint,data,u=b)=>post(path+"/"+endpoint,data,u.token);
 const status=async(endpoint,data,u=b)=>(await worker.dispatchFetch(api+path+"/"+endpoint,{method:"POST",headers:{Authorization:"Bearer "+u.token,"Content-Type":"application/json"},body:JSON.stringify(data)})).status;

const e={action:"add",name:"yak",png:"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="};
assert.equal(await status("emoji",e),403);
assert.equal(await status("emoji",{...e,png:"bad"},a),400);
assert.equal((await call("emoji",e,a))[0].code,":yak:");
assert.equal(await status("emoji",e,a),409);
const m=await send("Try :yak:");
await b.ask("reactions",{type:"react",channel_id:main,message_id:m.id,emoji:":yak:",on:true});
assert.equal((await call("library",{term:":yak:"})).length,1);
assert.deepEqual(await call("emoji",{action:"remove",name:"yak"},a),[]);
await assert.rejects(b.ask("reactions",{type:"react",channel_id:main,message_id:m.id,emoji:":fake:",on:true}),/one emoji/);
console.log("emoji checks passed");
}finally{await dispose()}
