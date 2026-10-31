const { videoPreParts } = require('../export');
// Accept settings, never arbitrary filter expressions from the renderer.
function previewFilters(value) {
  if (!value || typeof value.enabled !== 'boolean') throw new Error('Invalid preview settings');
  if (!value.enabled) return [];
  if (!['off', 'sp', 'lp', 'ep'].includes(value.enhance)) throw new Error('Invalid enhancement');
  const c = value.color;
  if (!c || typeof c.enabled !== 'boolean') throw new Error('Invalid color settings');
  const ranges = { brightness:[-.3,.3], contrast:[.5,2], saturation:[0,3], gamma:[.4,2], r:[-.5,.5], g:[-.5,.5], b:[-.5,.5] };
  for (const [key,[min,max]] of Object.entries(ranges)) {
    if (!Number.isFinite(c[key]) || c[key]<min || c[key]>max) throw new Error('Invalid color value');
  }
  const graph = videoPreParts(c, value.enhance, false).join(',');
  return graph ? [{name:'lavfi',label:'vhs-preview',params:{graph}}] : [];
}
module.exports = { previewFilters };
