// Build-time rendering only. No JS dependencies are shipped with Orbit.
import * as T from 'three';
import {DRACOLoader} from 'three/examples/jsm/loaders/DRACOLoader.js';
import {GLTFLoader} from 'three/examples/jsm/loaders/GLTFLoader.js';
import {MeshoptDecoder} from 'three/examples/jsm/libs/meshopt_decoder.module.js';
import {RoomEnvironment} from 'three/examples/jsm/environments/RoomEnvironment.js';

const renderer = new T.WebGLRenderer({alpha:true, antialias:true});
renderer.setSize(640,460);
renderer.toneMapping = T.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.05;
const scene = new T.Scene();
const pmrem = new T.PMREMGenerator(renderer);
scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
scene.environmentIntensity = 0.29;

function light(color, intensity, x, y, z) {
  const lamp = new T.DirectionalLight(color,intensity);
  lamp.position.set(x,y,z);
  scene.add(lamp);
}
light(0xfff0d8,3.7,-5,3,1);
light(0x68bfff,4,4,0.4,3);
light(0x82c7ff,2.5,4,-1,-3);

const draco = new DRACOLoader().setDecoderPath('/').setWorkerLimit(2);
const loader = new GLTFLoader().setDRACOLoader(draco).setMeshoptDecoder(MeshoptDecoder);
window.drawShip = async () => {
  const model = (await loader.loadAsync('ship.glb')).scene;
  scene.add(model);
  const resources = new Set();
  try {
    const camera = new T.OrthographicCamera(-320,320,230,-230,0.01,5000);
    const box = new T.Box3().setFromObject(model,true);
    const point = new T.Vector3();
    model.position.sub(box.getCenter(point));
    model.updateMatrixWorld(true);
    const distance = Math.max(150, box.getSize(point).length()*1.2);
    camera.far = distance * 3;
    camera.position.set(-0.96,0.64,-1).normalize().multiplyScalar(distance);
    camera.lookAt(0,0,0);
    camera.updateMatrixWorld();
    // Fit projected vertices so even a capital ship gets the same margin.
    const bounds = new T.Box3();
    model.traverse(obj => {
      if (!obj.isMesh) return;
      resources.add(obj.geometry);
      for (const material of [obj.material].flat()) {
        resources.add(material);
        for (const value of Object.values(material)) if (value?.isTexture) resources.add(value);
      }
      const vertices = obj.geometry.attributes.position;
      const matrix = new T.Matrix4().multiplyMatrices(camera.matrixWorldInverse,obj.matrixWorld);
      for (let i=0;i<vertices.count;i++)
        bounds.expandByPoint(point.fromBufferAttribute(vertices,i).applyMatrix4(matrix));
    });
    const size = bounds.getSize(point);
    if (!(size.x > 0 && size.y > 0)) throw Error('Empty mesh');
    camera.zoom = Math.min(615/size.x,435/size.y);
    const center = bounds.getCenter(point);
    camera.translateX(center.x);
    camera.translateY(center.y);
    camera.updateProjectionMatrix();
    renderer.render(scene,camera);
    return renderer.domElement.toDataURL('image/webp',0.95).split(',')[1];
  } finally {
    scene.remove(model);
    for (const resource of resources) {
      resource.image?.close?.();
      resource.dispose();
    }
  }
};
