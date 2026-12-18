// Las colecciones conservan enlaces y créditos. Las imágenes se muestran desde su origen.
const foto = (url, credito, ficha = url, miniatura = url) => ({ url, credito, ficha, miniatura });
const unsplash = id => foto(`https://images.unsplash.com/photo-${id}?auto=format&fit=max&w=1920&q=80`,
  'Unsplash', 'https://unsplash.com/license', `https://images.unsplash.com/photo-${id}?auto=format&fit=max&w=480&q=75`);
const pexels = id => foto(`https://images.pexels.com/photos/${id}/pexels-photo-${id}.jpeg?auto=compress&cs=tinysrgb&w=1920`,
  'Pexels', `https://www.pexels.com/photo/${id}/`, `https://images.pexels.com/photos/${id}/pexels-photo-${id}.jpeg?auto=compress&cs=tinysrgb&w=480`);
const commons = (ruta, nombre, credito) => foto(`https://upload.wikimedia.org/wikipedia/commons/${ruta}/${nombre}`,
  credito, `https://commons.wikimedia.org/wiki/File:${nombre}`);

async function consultar(url, signal) {
  const r = await fetch(url, { signal, cache: 'no-store', credentials: 'omit' });
  if (!r.ok) throw new Error('La fuente de imágenes no está disponible.');
  return r.json();
}

export const colecciones = {
  unsplash: { nombre: 'Unsplash', fotos: ['1470770841072-f978cf4d019e', '1500530855697-b586d89ba3ee', '1507525428034-b723cf961d3e'].map(unsplash) },
  picsum: { nombre: 'Lorem Picsum', fotos: [10, 29, 28, 57].map(id => foto(`https://picsum.photos/id/${id}/1920/1080`, 'Lorem Picsum',
    `https://picsum.photos/id/${id}/info`, `https://picsum.photos/id/${id}/480/270`)) },
  nasa: { nombre: 'NASA', fotos: [
    foto('https://eol.jsc.nasa.gov/DatabaseImages/scanned/highres/AS17/AS17-148-22727.JPG', 'NASA · Apolo 17',
      'https://eol.jsc.nasa.gov/Collections/EarthFromSpace/images.pl?photo=AS17-148-22727',
      'https://eol.jsc.nasa.gov/DatabaseImages/ISD/lowres/AS17/AS17-148-22727.JPG'),
    ...['AS08-14-2383', 'PIA00302'].map(id =>
      foto(`https://images-assets.nasa.gov/image/${id}/${id}~medium.jpg`, 'NASA', `https://images.nasa.gov/details/${id}`)),
  ] },
  noaa: { nombre: 'NOAA GOES', fotos: ['pr/1200x1200', 'cam/2000x2000'].map(ruta => {
    const [sector, tamano] = ruta.split('/');
    return foto(`https://cdn.star.nesdis.noaa.gov/GOES19/ABI/SECTOR/${sector}/GEOCOLOR/${tamano}.jpg`, 'NOAA / NESDIS',
      'https://goes.noaa.gov/', `https://cdn.star.nesdis.noaa.gov/GOES19/ABI/SECTOR/${sector}/GEOCOLOR/thumbnail.jpg`);
  }) },
  wikimedia: { nombre: 'Wikimedia Commons', fotos: [
    commons('c/c5', 'Moraine_Lake_17092005.jpg', 'Gorgo · Wikimedia Commons'),
    commons('7/75', 'Landscape0903.JPG', 'Davide Taviani · CC BY-SA 2.5'),
    commons('9/9a', 'Yosemite_Valley_from_Tunnel_View,_Yosemite_NP_-_Diliff.jpg', 'Diliff · Wikimedia Commons'),
  ] },
  openverse: { nombre: 'Openverse', async cargar(signal) {
    const { results } = await consultar('https://api.openverse.org/v1/images/?q=mountain&source=wikimedia&license=cc0,pdm&page_size=15', signal);
    return results.filter(x => x.url?.startsWith('https://upload.wikimedia.org/')).map(x =>
      foto(x.url, [x.creator, x.license?.toUpperCase(), 'Openverse'].filter(Boolean).join(' · '), x.foreign_landing_url));
  } },
  pexels: { nombre: 'Pexels', fotos: [417074, 1366919, 1287145].map(pexels) },
  chicago: { nombre: 'Art Institute of Chicago', async cargar(signal) {
    const { data } = await consultar('https://api.artic.edu/api/v1/artworks/search?q=landscape&limit=15&fields=id,image_id,artist_display,is_public_domain', signal);
    return data.filter(x => x.is_public_domain && x.image_id).map(x => {
      const base = `https://www.artic.edu/iiif/2/${x.image_id}/full`;
      return foto(`${base}/1686,/0/default.jpg`, x.artist_display || 'Art Institute of Chicago',
        `https://www.artic.edu/artworks/${x.id}`, `${base}/480,/0/default.jpg`);
    });
  } },
  met: { nombre: 'The Met', async cargar(signal) {
    const registros = await Promise.allSettled([437133, 437127, 436535, 435882].map(id =>
      consultar(`https://collectionapi.metmuseum.org/public/collection/v1/objects/${id}`, signal)));
    return registros.filter(r => r.status === 'fulfilled').map(r => r.value)
      .filter(x => x.isPublicDomain && x.primaryImage).map(x => foto(x.primaryImage,
        x.artistDisplayName || 'The Met', x.objectURL, x.primaryImageSmall || x.primaryImage));
  } },
  cleveland: { nombre: 'Cleveland Museum of Art', async cargar(signal) {
    const { data } = await consultar('https://openaccess-api.clevelandart.org/api/artworks/?q=landscape&has_image=1&limit=12', signal);
    return data.filter(x => x.images?.web?.url).map(x => foto(x.images.web.url,
      x.creators?.[0]?.description || 'Cleveland Museum of Art', x.url));
  } },
};

export async function fotosDe(coleccion, signal) {
  return coleccion.fotos ?? coleccion.cargar(signal);
}
