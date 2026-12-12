"use strict";
const byId=id=>document.getElementById(id);
const query=byId("query"),items=byId("items"),empty=byId("empty");
const id=document.body.dataset.id,launcher=id==="native.run";
const send=(cmd,params={})=>window.ipc.postMessage(JSON.stringify({cmd,...params}));
const names={"native.flow":"Копирование и перенос","native.path":"Файлы и папки","native.pack":"Архивы ZIP, TAR и TAR.GZ","native.srez":"Снимки и видео","native.clip":"История буфера","native.hub":"Управление приложениями","native.run":"Поиск команд"};
function node(tag,cls,text=""){const el=document.createElement(tag);el.className=cls;el.textContent=text;return el}
function button(text,cls,cmd,params){
 const b=node("button",cls,text);b.type="button";b.onclick=()=>send(cmd,params);
 b.dataset.key=cmd+JSON.stringify(params);return b
}
let apps=[],selected=0,payloadMeta=new Map();
function choose(i){
 const buttons=items.querySelectorAll(".result");
 if(!buttons.length){query.removeAttribute("aria-activedescendant");return}
 selected=(i+buttons.length)%buttons.length;
 buttons.forEach((b,j)=>b.setAttribute("aria-selected",String(j===selected)));
 query.setAttribute("aria-activedescendant",buttons[selected].id);
 buttons[selected].scrollIntoView({block:"nearest"});
}
let flowLabel="";
window.updateFlow=value=>{
 flowLabel=value||"";
 const detail=byId("flow-state");
 if(detail)detail.textContent=flowLabel||names["native.flow"];
};
function draw(){
 const focus=document.activeElement?.dataset.key;
 items.replaceChildren();
 const q=query.value.toLocaleLowerCase("ru").trim();
 const blocked=launcher&&apps.some(a=>a.id===id&&!a.enabled);
 const entries=blocked?[]:apps.filter(a=>a.id!==id);
 byId("count").textContent=launcher?"↑ ↓   Выбор     Enter   Открыть":"Установлено · "+entries.length;
 const match=s=>s.toLocaleLowerCase("ru").includes(q);
 for(const app of entries){
  const help=payloadMeta.get(app.id)?.help||names[app.id]||"Утилита native.";
  const isFlow=app.id==="native.flow"&&app.enabled&&app.actions.includes("flow.transfer.get_status");
  const search=help+(app.id==="native.pack"?" tgz gzip распаковка архиватор":"")+" "+(payloadMeta.get(app.id)?.tags||"")+(isFlow?" очередь передача перемещение копировать перенести":"");
  const cmds=[["Открыть","open",{id:app.id}]];
  if(app.actions.includes("srez.capture.open"))cmds.push(["Снимок","capture",{}],["Настройки","settings",{}]);
  if(app.actions.includes("clip.history.pause"))cmds.push(["Пауза","pause",{paused:true}],["Возобновить","pause",{paused:false}]);
  if(launcher){
   if(!app.enabled)continue;
   for(const [text,cmd,args] of cmds){
    const label=cmd==="open"?app.name:app.name+" · "+text;
    if(!match(label+" "+search+" "+app.id))continue;
    const b=button(label,"result",cmd,args);const detail=node("small","",help);
    if(isFlow){detail.id="flow-state";detail.textContent=flowLabel||help}
    const mark=(byId(app.id)||byId("native.extension")).content.cloneNode(true);
    if(mark)b.prepend(mark);
    b.append(detail);
    b.id="r"+items.childElementCount;b.setAttribute("role","option");items.append(b);
   }
   continue
  }
  if(!match(app.name+" "+search+" "+app.id))continue;
  const row=node("section","row"),label=node("div","label"),controls=node("div","controls");
  label.append(node("div","title",app.name),node("div","detail",app.enabled?help:"Связь отключена"));
  if(isFlow){const detail=label.querySelector(".detail");detail.id="flow-state";detail.textContent=flowLabel||help}
  const toggle=button("","switch","link",{id:app.id,enabled:!app.enabled});
  toggle.dataset.key="link-"+app.id;
  toggle.setAttribute("role","switch");toggle.setAttribute("aria-checked",String(app.enabled));
  toggle.title="Связь с "+app.name;toggle.setAttribute("aria-label",toggle.title);
  if(app.enabled && cmds.length>1){
   const menu=node("div","menu");menu.popover="auto";menu.id="commands-"+app.id;
   const more=node("button","","Действия");more.popoverTargetElement=menu;more.dataset.key="more-"+app.id;
   more.onclick=()=>{const r=more.getBoundingClientRect();menu.style.left=Math.max(8,Math.min(innerWidth-192,r.left))+"px";menu.style.top=(r.bottom+100>innerHeight?r.top-88:r.bottom+4)+"px"};
   for(const [text,cmd,args] of cmds.slice(1)){
    const action=button(text,"",cmd,args);
    action.addEventListener("click",()=>{menu.hidePopover();more.focus()});
    menu.append(action)
   }
   controls.append(more,menu)
  }
  const folder=button("Папка","","folder",{id:app.id});folder.title=app.executable;controls.append(folder);
  if(app.enabled)controls.append(button("Открыть","primary","open",{id:app.id}));
  const symbol=(byId(app.id)||byId("native.extension")).content.cloneNode(true);
  row.append(toggle);if(symbol)row.append(symbol);row.append(label,controls);items.append(row);
 }
 empty.hidden=items.childElementCount>0;
 empty.textContent=blocked?"Связь Run отключена. Включи её в Hub.":q?"Ничего не найдено":launcher?"Нет доступных команд. Проверь связи в Hub.":"Другие приложения native. появятся здесь после установки.";
 if(launcher)choose(selected);
 if(focus)Array.from(items.querySelectorAll("button")).find(el=>el.dataset.key===focus)?.focus({preventScroll:true});
}
window.render=payload=>{
 document.documentElement.dataset.theme=payload.core?.theme||"system";
 const quiet=payload.core?.notifications===false && payload.status==="Команда передана";
 flowLabel=payload.flow||"";
 payloadMeta=new Map((payload.manifests||[]).map(m=>[m.id,m]));
 apps=payload.apps;byId("status").textContent=(!quiet&&payload.status)||(launcher?"Поиск по названию и действию":"Связи на этом компьютере");draw()
};
query.oninput=()=>{selected=0;draw()};
byId("reload").onclick=()=>send("refresh");
if(launcher){
 query.placeholder="Приложение или команда";query.setAttribute("role","combobox");query.setAttribute("aria-expanded","true");
 query.setAttribute("aria-controls","items");items.setAttribute("role","listbox");
 query.onkeydown=e=>{
  if(e.key==="Escape"){e.preventDefault();query.value="";selected=0;draw();return}
  if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();choose(selected+(e.key==="ArrowDown"?1:-1))}
  if(e.key==="Enter"&&!e.repeat)items.children[selected]?.click();
 };
 query.focus()
}
send("refresh");
