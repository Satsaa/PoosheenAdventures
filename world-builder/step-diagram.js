'use strict';

// The left diagram is the scheduler's dependency closure. The right tree
// is one replayed pass, including every attempt in execution order.
function stepDiagram(root) {
  function element(tag,cls,text) {
    const el=document.createElement(tag);
    if (cls) el.className=cls;
    if (text!=null) el.textContent=text;
    return el;
  }
  const title=key=>key.replace(/[-_]/g,' ').replace(/^./,c=>c.toUpperCase());
  const label=n=>n.title || title(n.id);
  const eventName=e=>title(e.id.slice(e.id.lastIndexOf('/')+1).replace('#',' #'));
  const number=v=>typeof v==='number' ? v.toLocaleString(undefined,{maximumSignificantDigits:6}) : String(v);
  const duration=ms=>ms<0.01 ? '<0.01 ms' : number(+ms.toFixed(2))+' ms';
  const notice=text=>element('p','diagramNote',text);
  const flow=element('section','stepFlow'),branch=element('section','stepBranch');
  const lookup=new Map();
  let active=0,selection=0,observer,closeResult;
  function reset(visible) {
    closeResult?.();
    active++;
    selection++;
    observer?.disconnect();
    lookup.clear();
    root.hidden=!visible;
    root.classList.remove('inBranch');
    flow.replaceChildren();
    branch.replaceChildren();
    root.replaceChildren(...(visible ? [notice('Loading steps…')] : []));
  }

  function drawFlow(nodes,select) {
    const row=50,cols=300;
    const heading=element('h2','stepHeading','Dependencies');
    heading.append(element('small','',nodes.length+' nodes'));
    const scroll=element('div','flowScroll'),chart=element('div','flowChart');
    chart.style.height=nodes.length*row+'px';
    const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg');
    svg.setAttribute('viewBox','0 0 '+cols+' '+nodes.length*row);
    svg.setAttribute('preserveAspectRatio','none');
    svg.setAttribute('aria-hidden','true');
    chart.append(svg);
    const lanes=[],links=[];
    nodes.forEach((node,i)=>{
      const button=element('button','flowNode',label(node));
      button.dataset.step=node.id;
      button.dataset.state=node.skipped?'skipped':node.reference?'category':node.composite?'view':'pass';
      button.style.top=(i*row+(row-38)/2)+'px';
      button.title=node.reason || node.path;
      const inputs=node.inputs.map(id=>label(lookup.get(id).node));
      button.setAttribute('aria-description',inputs.length?'Inputs include '+inputs.join(', '):'No inputs');
      button.onclick=()=>select(node,true);
      chart.append(button);
      lookup.set(node.id,{button,node,i});
      for (const id of node.inputs) {
        const from=lookup.get(id),y=from.i*row+row/2,v=i*row+row/2;
        const path=document.createElementNS(ns,'path');
        // Route consecutive steps straight down. Other links travel in
        // reusable lanes around the nodes, splitting to either side.
        if (from.i===i-1) {
          path.setAttribute('d','M150 '+(y+19)+'V'+(v-20)+'m-4-5 4 5 4-5');
        } else {
          let lane=0;
          while (lanes[lane]>=from.i) lane++;
          lanes[lane]=i;
          const sign=lane%2 ? 1 : -1;
          const x=150+sign*80,offset=16+Math.floor(lane/2)*10;
          const a=y+6,b=v-6;
          path.setAttribute('d','M'+x+' '+a+'h'+sign*(offset-6)+'q'+sign*6+' 0 '+sign*6+' 6V'+(b-6)+
            'q0 6 '+(-sign*6)+' 6H'+x+'m'+sign*5+' -4l'+(-sign*5)+' 4 '+sign*5+' 4');
        }
        if (from.node.skipped) path.setAttribute('stroke-dasharray','3 4');
        svg.append(path);
        links.push({path,from:id,to:node.id});
      }
    });
    scroll.append(chart);
    flow.replaceChildren(heading,scroll);
    return id=>{
      for (const [key,{button}] of lookup) button.setAttribute('aria-pressed',String(key===id));
      for (const link of links) {
        const on=link.from===id || link.to===id;
        link.path.classList.toggle('highlight',on);
        if (on) svg.append(link.path);
      }
    };
  }

  function operations(events,heading,choose) {
    const search=element('input','stepSearch');
    search.type='search';
    search.placeholder='Find an operation or rule';
    search.setAttribute('aria-label',search.placeholder);
    const count=element('small');
    heading.insertBefore(count,heading.lastChild);
    const list=element('div','stepEvents'),space=element('div','eventSpace');
    list.tabIndex=0;
    list.setAttribute('role','listbox');
    list.setAttribute('aria-label','Nested operations');
    list.append(space);
    const info=element('div','eventInfo');
    branch.replaceChildren(heading,search,list,info);
    const row=36,origin=events[0].id.length;
    let visible=events,selected,first=-1,last=-1;
    function showInfo(e) {
      selected=e;
      choose(e);
      const path=element('strong','eventPath',e.id.split('/').join(' / '));
      const facts=element('dl','eventFacts');
      const add=(k,v)=>facts.append(element('dt','',k),element('dd','',number(v)));
      add('Status',title(e.status));
      add('Replay',duration(e.ms));
      for (const [key,value] of Object.entries(e.indicators)) add(key,value);
      info.replaceChildren(path,...(e.reason?[notice(e.reason)]:[]),facts);
      info.scrollTop=0;
      paint(true);
    }
    // A dense map can contain thousands of individual grammar rewrites.
    // Keep the entire sequence addressable while mounting only visible rows.
    function paint(force=false) {
      const start=Math.max(0,Math.floor(list.scrollTop/row)-4);
      const end=Math.min(visible.length,Math.ceil((list.scrollTop+list.clientHeight)/row)+4);
      if (!force && first===start && last===end) return;
      first=start; last=end;
      const rows=[];
      list.removeAttribute('aria-activedescendant');
      for (let i=start;i<end;i++) {
        const e=visible[i],depth=e.id.slice(origin).split('/').length-1;
        const item=element('div','eventRow');
        item.id='eventRow'+i;
        item.style.top=i*row+'px';
        item.style.setProperty('--level',depth);
        item.dataset.status=e.status;
        item.setAttribute('role','option');
        item.setAttribute('aria-selected',String(e===selected));
        item.setAttribute('aria-posinset',i+1);
        item.setAttribute('aria-setsize',visible.length);
        if (e===selected) list.setAttribute('aria-activedescendant',item.id);
        const summary=e.indicators.rule || e.indicators.role || e.indicators.kind;
        const text=eventName(e)+(summary ? ' · '+summary : '');
        item.append(element('span','eventName',text),
          element('small','',e.status==='complete'?duration(e.ms):title(e.status)));
        if (e.preview || e.renderer) {
          item.classList.add('hasResult');
          item.setAttribute('aria-description','Map available');
        }
        item.title=e.reason || e.id;
        item.onclick=()=>showInfo(e);
        rows.push(item);
      }
      space.replaceChildren(...rows);
    }
    function filter() {
      const q=search.value.toLowerCase().trim();
      visible=!q ? events : events.filter(e=>
        [eventName(e),e.id,e.key,e.status,e.reason,...Object.values(e.indicators)].join(' ').toLowerCase().includes(q));
      count.textContent=visible.length.toLocaleString()+' / '+events.length.toLocaleString();
      space.style.height=visible.length*row+'px';
      list.scrollTop=0;
      if (visible.length) showInfo(visible[0]);
      else { choose(null); info.replaceChildren(notice('No matching operations')); paint(true); }
    }
    list.onscroll=()=>paint();
    list.onkeydown=e=>{
      const i=visible.indexOf(selected);
      const next={ArrowDown:i+1,ArrowUp:i-1,Home:0,End:visible.length-1}[e.key];
      if (!Number.isInteger(next) || !visible.length) return;
      e.preventDefault();
      const j=Math.max(0,Math.min(next,visible.length-1));
      list.scrollTop=Math.max((j+1)*row-list.clientHeight,Math.min(list.scrollTop,j*row));
      showInfo(visible[j]);
    };
    search.oninput=filter;
    observer=new ResizeObserver(()=>paint());
    observer.observe(list);
    filter();
  }

  async function show(load,showResult) {
    const token=active;
    try {
      const result=await load();
      if (token!==active) return;
      const {nodes}=result;
      root.replaceChildren(flow,branch);
      const highlight=drawFlow(nodes,select);
      async function select(node,open) {
        closeResult?.();
        const job=++selection;
        observer?.disconnect();
        highlight(node.id);
        if (open) root.classList.add('inBranch');
        const heading=element('h2','stepHeading');
        const back=element('button','stepBack','←');
        back.setAttribute('aria-label','Back to dependencies');
        back.onclick=()=>{
          closeResult?.();
          root.classList.remove('inBranch');
          lookup.get(node.id).button.focus();
        };
        const caption=element('span','',label(node));
        heading.append(back,caption);
        const toggle=element('button','resultToggle','Map');
        toggle.hidden=true;
        heading.append(toggle);
        function choose(event) {
          const preview=event?.preview;
          toggle.hidden=!(preview || event?.renderer);
          toggle.onclick=()=>closeResult ? closeResult() : openResult(event);
        }
        function openResult(event) {
          const panel=element('div','stepResult');
          branch.append(panel);
          branch.classList.add('showResult');
          if (!event.preview) caption.textContent=eventName(event);
          toggle.textContent='Operations';
          toggle.setAttribute('aria-pressed','true');
          const release=showResult(panel,node,event);
          closeResult=()=>{
            closeResult=null;
            release();
            panel.remove();
            branch.classList.remove('showResult');
            caption.textContent=label(node);
            toggle.textContent='Map';
            toggle.setAttribute('aria-pressed','false');
          };
        }
        if (node.skipped || node.composite || node.reference) {
          const message=node.reason || 'Combined view of '+node.inputs.map(id=>label(lookup.get(id).node)).join(', ');
          branch.replaceChildren(heading);
          if (node.preview) openResult(node);
          else branch.append(notice(node.reference ? 'No map output' : message));
          return;
        }
        branch.replaceChildren(heading,notice('Replaying operations…'));
        try {
          const data=await load(node.id);
          if (job===selection) operations(data.events,heading,choose);
        } catch (error) {
          if (job===selection) branch.replaceChildren(heading,notice(error.message));
        }
      }
      const target=nodes.at(-1);
      const scroll=flow.querySelector('.flowScroll');
      scroll.scrollTop=scroll.scrollHeight;
      // Wide screens show the trace alongside the graph. Defer that
      // request on a phone until a node opens or the layout widens.
      if (branch.clientWidth) select(target,false);
      else {
        highlight(target.id);
        observer=new ResizeObserver(()=>{
          if (token===active && branch.clientWidth && !branch.childElementCount) select(target,false);
        });
        observer.observe(branch);
      }
    } catch (error) {
      if (token===active) root.replaceChildren(notice(error.message));
    }
  }
  return {reset,show};
}
