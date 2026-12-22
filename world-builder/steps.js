'use strict';

// Synchronous work scopes. The execution itself defines the tree, including
// repeated attempts, optional passes and steps supplied by other modules.
const GenerationSteps=(()=>{
  const now=()=>globalThis.performance?.now() ?? Date.now();
  function sequence(stages,context,after) {
    for (const {id,run,when,reason} of stages) {
      if (when && !when(context)) this.skip(id,reason);
      else this.run(id,()=>{
        run(context);
        after?.(context);
      });
    }
  }
  function value(id,work) {
    return this.run(id,()=>this.output(id,work()));
  }
  // No event objects, clocks or output copies in ordinary builds.
  const idle={
    reset(){},
    run:(_,work)=>work(),value:(_,work)=>work(),sequence,
    output:(_,data)=>data,snapshot(){},publish(){},result(){},indicator(){},mark(){},skip(){},reject(){},cached(){},
    get selected(){return false;}
  };

  function create({onStep,record=false,target,onPublish,resultOnly=false}={}) {
    if (!record && !onStep && !target) return onPublish ? {...idle,publish:onPublish} : idle;
    const root={id:'',counts:new Map()},events=[],stop=Symbol('step complete');
    let current=root,frame,ordinal=0;
    function status(state,reason) {
      current.entry.status=state;
      if (reason) current.entry.reason=reason;
    }
    const steps={
      events,sequence,value,
      reset() {
        if (current!==root) throw new Error('Cannot reset an active generation');
        root.counts.clear();
        events.length=ordinal=0;
      },
      get selected(){return current.id===target;},
      // Record availability in the trace. Materialize just the requested
      // map, before a later operation can modify the same buffers.
      result(renderer,read,source) {
        current.entry.renderer=renderer;
        if (resultOnly && this.selected) current.result=()=>({renderer,data:read(),source});
      },
      publish(view,data) {
        if (data!==undefined) {
          current.entry.preview=view.id;
          if (this.selected) current.outputs.preview={view,data};
        }
        onPublish?.(view,data);
      },
      indicator(key,value) {
        if (value!==null && !['string','number','boolean'].includes(typeof value)) throw new TypeError('Expected a scalar indicator');
        current.entry.indicators[key]=value;
      },
      // Only a selected step can retain spatial annotations and outputs.
      // Copy at the boundary, before later passes mutate shared buffers.
      mark(kind,data) {
        if (this.selected) current.marks.push({kind,...data});
      },
      // Derived views are computed on demand and never change the trace.
      snapshot(key,read) {
        if (this.selected) current.outputs[key]=read();
      },
      output(key,data) {
        if (this.selected) current.outputs[key]=data;
        if (typeof data==='number') this.indicator(key,data);
        else if (data!=null) {
          const count=data.length ?? data.size;
          if (typeof count==='number') this.indicator(key,count);
        }
        return data;
      },
      reject(reason){status('rejected',reason);},
      cached(reason){status('cached',reason);},
      skip(id,reason){this.run(id,()=>status('skipped',reason));},
      run(key,work) {
        if (typeof key!=='string' || !key || /[\/#]/.test(key)) throw new Error('Invalid generation step '+key);
        const parent=current;
        const occurrence=(parent.counts.get(key)||0)+1;
        parent.counts.set(key,occurrence);
        const id=(parent.id?parent.id+'/':'')+key+(occurrence>1?'#'+occurrence:'');
        const entry={id,key,parent:parent.id||null,order:ordinal++,status:'complete',indicators:{}};
        if (record) events.push(entry);
        current={id,entry,counts:new Map()};
        if (id===target) Object.assign(current,{outputs:{},marks:[]});
        const start=now();
        try {
          const result=work();
          entry.ms=now()-start;
          if (id===target) {
            frame=structuredClone(resultOnly ? current.result?.() : {step:entry,outputs:current.outputs,marks:current.marks});
            throw stop;
          }
          onStep?.(entry);
          return result;
        } catch (error) {
          if (error!==stop && entry.ms===undefined) {
            status('failed',error.message);
            entry.ms=now()-start;
            onStep?.(entry);
          }
          throw error;
        } finally {
          current=parent;
        }
      },
      replay(execute) {
        try { execute(steps); }
        catch (error) {
          if (error===stop) return frame;
          throw error;
        }
        throw new RangeError('Unknown generation step '+target);
      }
    };
    return steps;
  }
  function replay(id,execute) {
    if (!id) throw new RangeError('A step ID is required');
    return create({target:id}).replay(execute);
  }
  // Compile the actual work, including dependencies used only for generation.
  // A preview can only inherit fields from steps that ran before it.
  function program(definitions,checkpoints) {
    const byId=new Map(),order=[],active=new Set(),done=new Set();
    for (const def of definitions) {
      const {id,group,preview,composite,needs=[]}=def;
      if (!id || /[#/]/.test(id) || byId.has(id)) throw new Error('Invalid or duplicate step '+id);
      // A composite requests existing previews. It owns no data, work
      // or cache entry of its own.
      if (composite && (preview || def.run || needs.length || !composite.inputs?.length))
        throw new Error('Invalid composite view '+id);
      const view=composite ? {...composite,id,composite:true} :
        preview && {...preview,id,deferred:!!def.deferred};
      // Rendering cannot introduce generation dependencies. Only a
      // standalone composition may request its own set of source views.
      const deps=[...new Set(composite ? composite.inputs : needs)];
      const groups=group ? group.split('/') : [];
      const traceKey=def.traceKey || id;
      byId.set(id,{...def,view,deps,groups,traceKey,path:[...groups,traceKey].join('/')});
    }
    function visit(id) {
      if (done.has(id)) return;
      if (active.has(id)) throw new Error('Circular step dependency '+id);
      const def=byId.get(id);
      if (!def) throw new RangeError('Missing step '+id);
      active.add(id);
      for (const dep of def.deps) {
        visit(dep);
        if (!def.composite && byId.get(dep).composite)
          throw new Error('Generation cannot depend on a composite view '+dep);
      }
      // A projection may reach through private passes to public ancestors,
      // but never read a sibling or a descendant, even on a warm cache.
      if (def.view) {
        def.view.inputs ??= def.deps.filter(id=>byId.get(id).view);
        const ancestors=new Set(def.deps);
        for (const dep of ancestors) for (const input of byId.get(dep).deps) ancestors.add(input);
        for (const dep of def.view.inputs) {
          if (!byId.get(dep)?.view) throw new Error('Missing preview input '+dep);
          if (!ancestors.has(dep)) throw new Error('Preview '+id+' cannot read non-ancestor '+dep);
        }
      }
      active.delete(id);
      order.push(def);
      done.add(id);
    }
    for (const id of byId.keys()) visit(id);
    const views=order.filter(d=>d.view).map(d=>d.view);
    const categories=new Map();
    for (const v of views) if (v.parent) {
      const parent=byId.get(v.parent)?.view;
      if (!parent?.renderer || parent.parent || v.parent===v.id)
        throw new Error('Invalid preview parent '+v.parent);
      const group=byId.get(v.parent).group;
      if (group && group===byId.get(v.id).group) categories.set(group,parent);
    }
    const values=new Map(),keys=new Map();
    let config;
    const dirty=new Set();
    function configure(options) {
      config=options;

      for (const d of order) {
        const enabled=!d.when || !!d.when(config);
        const key=enabled ? JSON.stringify([d.key?.(config)]) : null;
        if (key!==keys.get(d.id) || (enabled && d.deps.some(id=>dirty.has(id)))) {
          values.delete(d.id);
          dirty.add(d.id);
        }
        keys.set(d.id,key);
        if (checkpoints?.has(d.id)) values.set(d.id,checkpoints.get(d.id));
      }
      checkpoints=null;
    }
    function read(id) { return values.get(id); }
    function required(targets) {
      if (!config) throw new Error('Configure steps before running');
      const wanted=new Set();
      function requireStep(id) {
        const d=byId.get(id);
        if (!d) throw new RangeError('Unknown generation step '+id);
        if (wanted.has(id)) return;
        wanted.add(id);
        if (keys.get(id)!==null) for (const dep of d.deps) requireStep(dep);
      }
      for (const id of targets) requireStep(id);
      return wanted;
    }
    function run(steps,targets,{reportSkipped=false}={}) {
      const wanted=required(targets),ran=[],packets=new Map(),results=new Map();
      // A pending declaration clears stale results even if the user
      // chooses an earlier step and never requests its descendants.
      for (const view of views) if (dirty.has(view.id))
        packets.set(view.id,view.composite ? {view} : {view,pending:true});
      const selected=order.filter(d=>!d.composite && (wanted.has(d.id) || reportSkipped && d.deferred));
      const result=id=>results.has(id) ? results.get(id) : values.get(id);
      function execute(d) {
        const {id,view}=d;
        if (!wanted.has(id) || keys.get(id)===null) {
          steps.skip(d.traceKey,d.reason);
          return;
        }
        steps.run(d.traceKey,()=>{
          if (values.has(id)) return steps.cached('Inputs unchanged');
          const inputs=Object.fromEntries(d.deps.map(key=>[key,result(key)]));
          const value=d.run({config,steps,inputs});
          if (view) {
            const data=d.project ? d.project(value) : value;
            if (data===undefined) throw new Error('Missing output for '+id);
            steps.publish(view,data);
            packets.set(id,{view,data});
          }
          results.set(id,value);
          ran.push(id);
        });
      }
      function executeGroup(list,depth) {
        for (let i=0;i<list.length;) {
          const d=list[i++],key=d.groups[depth];
          if (!key) { execute(d); continue; }
          const start=i-1;
          while (i<list.length && list[i].groups[depth]===key) i++;
          const group=list.slice(start,i);
          steps.run(key,()=>{
            if (group.every(p=>values.has(p.id) || keys.get(p.id)===null)) return steps.cached('Inputs unchanged');
            executeGroup(group,depth+1);
          });
        }
      }
      executeGroup(selected,0);
      // Commit only a successful run. After an exception the next request
      // must still receive every new field, including upstream results.
      for (const [id,value] of results) values.set(id,value);
      dirty.clear();
      const changed=ran.find(id=>byId.get(id).reportChange) || ran.find(id=>byId.get(id).view) || 'none';
      return {changed,ran,previews:[...packets.values()]};
    }
    // A replay of a nested attempt starts with its actual input checkpoints.
    // Re-run the containing step so no intermediate buffers need to be kept.
    function before(path) {
      const restored=new Map();
      const target=order.find(d=>path===d.path || path.startsWith(d.path+'/'));
      if (target) {
        const deps=new Set(target.deps);
        for (const id of deps) for (const dep of byId.get(id).deps) deps.add(dep);
        for (const id of deps) if (values.has(id)) restored.set(id,values.get(id));
      }
      const copy=program(definitions,restored);
      copy.configure(config);
      return copy;
    }
    // Follow the same enabled edges as execution, even when later passes
    // happen to be cached. A composite contributes only its display inputs.
    function diagram(wanted,target) {
      const current=byId.get(target).group;
      const nodes=new Map(),alias=new Map();
      for (const d of order) if (wanted.has(d.id)) {
        const category=d.group!==current && categories.get(d.group);
        const id=category ? category.id : d.id;
        alias.set(d.id,id);
        const skipped=keys.get(d.id)===null;
        if (!nodes.has(id)) nodes.set(id,category ?
          {id,path:d.group,title:category.title,reference:true,inputs:[]} :
          {id,path:d.path,title:d.view?.detail || d.view?.title,inputs:[],
            composite:!!d.composite,skipped,reason:skipped ? d.reason : undefined});
        if (skipped) continue;
        const node=nodes.get(id);
        if (d.view?.renderer) node.preview=d.id;
        for (const dep of d.deps) {
          const input=alias.get(dep);
          if (input!==id && !node.inputs.includes(input)) node.inputs.push(input);
        }
      }
      return [...nodes.values()];
    }
    function subgraph(target,focus,event) {
      const wanted=required([target]);
      const nodes=diagram(wanted,target);
      if (focus==null) return {nodes};
      if (!wanted.has(focus)) throw new RangeError('Step outside selected subgraph '+focus);
      const d=byId.get(focus);
      if (d.composite || keys.get(focus)===null) return {nodes,events:[]};
      if (!values.has(focus)) throw new Error('Build the selected step before inspecting it');
      if (event!=null) {
        if (event!==d.path && !event.startsWith(d.path+'/')) throw new RangeError('Operation outside selected step');
        const trace=create({target:event,resultOnly:true});
        const result=trace.replay(s=>before(d.path).run(s,[focus]));
        if (!result) throw new RangeError('Operation has no map');
        if (result.source && (!byId.get(result.source)?.view || !required(d.deps).has(result.source)))
          throw new RangeError('Map source outside step inputs');
        return {result};
      }
      // Reuse the pass inputs and record only the selected branch. Do not
      // retain a second world, per-operation snapshots, or the replay result.
      const trace=create({record:true});
      before(d.path).run(trace,[focus]);
      const events=trace.events.filter(e=>e.id===d.path || e.id.startsWith(d.path+'/'));
      return {nodes,events};
    }
    return {views,configure,read,run,before,subgraph,
      defaults:order.filter(d=>!d.deferred && !d.composite).map(d=>d.id)};
  }
  // Only published fields cross the worker boundary. Derived previews
  // receive the transitive inputs they declare, never the final world.
  function previews() {
    const records=new Map();
    function dependencies(id,seen=new Set(),path=new Set()) {
      if (path.has(id)) throw new Error('Circular preview input '+id);
      if (seen.has(id)) return seen;
      const record=records.get(id);
      if (!record) throw new RangeError('Missing preview input '+id);
      path.add(id);
      for (const key of record.view.inputs || []) dependencies(key,seen,path);
      path.delete(id);
      seen.add(id);
      return seen;
    }
    function apply(updates) {
      const changed=new Set();
      for (const {view,data,pending} of updates) {
        if (!view.id) throw new Error('Preview requires a step ID');
        if (!pending && data===undefined && !view.deferred && !view.composite) records.delete(view.id);
        else records.set(view.id,{view,data});
        changed.add(view.id);
      }
      const affected=new Set(changed);
      for (const id of records.keys()) {
        if ([...dependencies(id)].some(key=>changed.has(key))) affected.add(id);
      }
      return affected;
    }
    function read(id) {
      const data={};
      for (const key of dependencies(id)) {
        if (records.get(key).view.composite) continue;
        const source=records.get(key).data;
        if (source===undefined) throw new Error('Pending preview '+key);
        for (const field of Object.keys(source)) {
          if (Object.hasOwn(data,field)) throw new Error('Duplicate preview field '+field);
          data[field]=source[field];
        }
      }
      return data;
    }
    function views() {
      const order=new Set();
      for (const id of records.keys()) dependencies(id,order);
      return [...order].map(id=>records.get(id).view).filter(v=>v.renderer);
    }
    const pending=id=>[...dependencies(id)].filter(key=>!records.get(key).view.composite && records.get(key).data===undefined);
    return {apply,read,views,pending};
  }
  return {create,idle,replay,program,previews};
})();
if (typeof module!=='undefined') module.exports=GenerationSteps;
