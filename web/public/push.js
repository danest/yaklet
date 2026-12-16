// Keep notification text generic, including on shared lock screens.
self.addEventListener("push", event => event.waitUntil((async()=>{
 let path="/";
 try{
  const store=await caches.open("yaklet-alerts");
  let latest=0;
  for(const item of await store.keys()){
   const url=new URL(item.url);
   if(url.origin!==location.origin||!/^\/api\/workspaces\/[\w-]+\/inbox$/.test(url.pathname))continue;
   const response=await fetch(url,{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({action:"list",filter:"Unread"})});
   if(!response.ok)continue;
   const m=(await response.json()).find(r=>r.direct||r.mention);
   if(m&&m.sent_at_ms>latest){
    latest=m.sent_at_ms;
    path="/w/"+url.pathname.split("/")[3]+"?at="+[m.channel_id,m.id,m.parent_id].filter(Boolean).join(".");
   }
  }
 }catch{}
 await self.registration.showNotification("Yaklet",{body:"Check your inbox for new activity.",icon:"/apple-touch-icon.png",tag:"yaklet-inbox",data:path});
})()));
self.addEventListener("notificationclick",event=>{
 event.notification.close();
 event.waitUntil(self.clients.openWindow(event.notification.data||"/"));
});
