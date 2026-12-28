// Classical CAN, channel zero. Only request the gs_usb interface used by
// candleLight and the Cyder SH-C31A. No access to other USB device classes.
export const filters = [{vendorId:0x1d50, productId:0x606f, classCode:0xff}];

function words(...values) {
  const data = new DataView(new ArrayBuffer(values.length * 4));
  values.forEach((value,i) => data.setUint32(4*i,value,true));
  return data;
}

// Choose an exact bitrate within the adapter's reported segment limits.
// Prefer the closest sample point, then the highest time resolution.
export function timing(info, rate) {
  const [clock,min1,max1,min2,max2,sjw,minBrp,maxBrp,step] =
    Array.from({length:9}, (_,i) => info.getUint32(4*i+4,true));
  if (![10000,20000,50000,100000,125000,250000,500000,800000,1000000].includes(rate)
      || !clock || !min1 || !min2 || !sjw || !minBrp || !step)
    throw Error('Invalid CAN timing parameters.');
  const sample = rate > 800000 ? .75 : rate > 500000 ? .8 : .875;
  let best, error = Infinity;
  for (let brp=minBrp; brp<=Math.min(maxBrp,65536); brp+=step) {
    const total = clock / rate / brp;
    if (!Number.isInteger(total)) continue;
    const lo = Math.max(min2,total-1-max1), hi = Math.min(max2,total-1-min1);
    if (lo > hi) continue;
    const t2 = Math.min(hi,Math.max(lo,Math.round(total*(1-sample))));
    const t1 = total-1-t2;
    const delta = Math.abs(1-t2/total-sample);
    if (delta < error) {
      error = delta;
      best = words(Math.floor(t1/2),Math.ceil(t1/2),t2,1,brp);
    }
  }
  if (!best) throw Error('Adapter cannot use the selected bitrate.');
  return best;
}

function setup(request) {
  return {requestType:'vendor',recipient:'interface',request,index:0,
    value:request === 0 || request === 5 ? 1 : 0};
}

function check(result, length) {
  if (result.status !== 'ok' || (result.bytesWritten ?? result.data?.byteLength) !== length)
    throw Error('Incomplete USB transfer. Check the adapter and its firmware.');
}

export class CanUsb {
  constructor(device, receive, error) {
    this.device = device;
    this.receive = receive;
    this.error = error;
    this.sequence = 0;
    this.timers = new Map();
    this.queue = new Map();
  }

  async set(request,data) {
    check(await this.device.controlTransferOut(setup(request),data),data.byteLength);
  }
  async get(request,length) {
    const reply = await this.device.controlTransferIn(setup(request),length);
    check(reply,length);
    return reply.data;
  }

  async open(rate) {
    const device = this.device;
    await device.open();
    if (device.configuration?.configurationValue !== 1) await device.selectConfiguration(1);
    const iface = device.configuration.interfaces.find(i => i.interfaceNumber === 0)?.alternate;
    if (iface?.interfaceClass !== 255) throw Error('Expected a gs_usb CAN adapter.');
    const endpoint = dir => iface.endpoints.find(e => e.type === 'bulk' && e.direction === dir)?.endpointNumber;
    this.input = endpoint('in');
    this.output = endpoint('out');
    if (!this.input || !this.output) throw Error('Missing gs_usb bulk endpoints.');
    await device.claimInterface(0);
    this.claimed = true;
    await this.set(0,words(0xbeef)); // Host format, little endian
    await this.get(5,12);           // Device configuration
    await this.set(2,words(0,0));   // Reset before setting channel timing
    await this.set(1,timing(await this.get(4,40),rate));
    await this.set(2,words(1,0));   // Normal mode, no FD or hardware timestamps
    this.running = true;
    this.start = performance.now();
    this.read().catch(e => { if (this.running) this.error(e); });
  }

  async read() {
    while (this.running) {
      const {status,data} = await this.device.transferIn(this.input,64);
      if (!this.running) break;
      if (status !== 'ok' || !data || data.byteLength < 20 || data.getUint8(9) !== 0)
        throw Error('Unexpected USB CAN packet.');
      const flags = data.getUint8(10);
      if (flags & 1) throw Error('CAN receive overflow. Capture is incomplete.');
      if (flags & 2) throw Error('CAN FD requires an FD-capable driver.');
      const echo = data.getUint32(0,true), tx = echo !== 0xffffffff;
      if (tx) {
        if (echo !== this.pending) continue;
        clearTimeout(this.watchdog);
        this.pending = undefined;
      }
      const dlc = data.getUint8(8);
      const bytes = new Uint8Array(data.buffer,data.byteOffset+12,Math.min(dlc,8));
      this.receive(data.getUint32(4,true),dlc,bytes,tx,performance.now()-this.start);
      if (tx) this.writeNext();
    }
  }

  arm() {
    if (!this.running) throw Error('Connect an adapter first.');
    this.armed = true;
  }

  // Never queue a burst of missed intervals. Both the USB write and the
  // adapter echo must finish before another frame can be submitted.
  send({id,extended,data,cycle,key=0}) {
    if (!this.running || !this.armed) throw Error('TX is disabled.');
    if (!Number.isSafeInteger(key) || key<0 || this.timers.has(key))
      throw Error('Invalid or active transmit row.');
    if (typeof extended !== 'boolean' || !Number.isInteger(id) || id<0 || id>(extended?0x1fffffff:0x7ff)
        || !Array.isArray(data) || data.length>8 || data.some(b=>!Number.isInteger(b)||b<0||b>255)
        || !Number.isInteger(cycle) || cycle<0 || cycle>9999)
      throw Error('Check the CAN ID, payload and cycle.');
    const packet = words(0,id|(extended?0x80000000:0),data.length,0,0);
    new Uint8Array(packet.buffer,12).set(data);
    const enqueue = () => {
      // Coalesce late ticks per row while another frame awaits its echo.
      if (!this.armed || (cycle && !this.timers.has(key))) return;
      this.queue.set(cycle ? key : Symbol(),packet);
      this.writeNext();
    };
    if (cycle) this.timers.set(key,setInterval(enqueue,cycle));
    enqueue();
  }

  async writeNext() {
    if (!this.armed || !this.queue.size || this.writing || this.pending !== undefined) return;
    const [key,packet] = this.queue.entries().next().value;
    this.queue.delete(key);
    this.writing = true;
    this.pending = this.sequence++ % 10;
    packet.setUint32(0,this.pending,true);
    this.watchdog = setTimeout(() => this.error(Error('No TX echo. Check the bitrate, wiring and peer.')),1500);
    try {
      check(await this.device.transferOut(this.output,packet),20);
    } catch (e) {
      if (this.running) this.error(e);
    } finally {
      this.writing = false;
      this.writeNext();
    }
  }

  cancel(key) {
    clearInterval(this.timers.get(key));
    this.timers.delete(key);
    this.queue.delete(key);
  }

  stop() {
    this.armed = false;
    for (const timer of this.timers.values()) clearInterval(timer);
    this.timers.clear();
    this.queue.clear();
  }
  async close() {
    this.stop();
    this.running = false;
    clearTimeout(this.watchdog);
    if (this.claimed) {
      this.claimed = false;
      await this.set(2,words(0,0)).catch(()=>{});
      await this.device.releaseInterface(0).catch(()=>{});
    }
    if (this.device.opened) await this.device.close().catch(()=>{});
  }
}
