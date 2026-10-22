import React, { useEffect } from 'react';
import { useAgronomy } from '@/capabilities/field-research/field/state/AgronomyContext';
import { Link } from 'react-router-dom';

const SeasonList: React.FC = () => {
  const { seasons, fetchSeasons, loading, deleteSeason } = useAgronomy();

  useEffect(() => {
    fetchSeasons();
  }, []); // eslint-disable-line

  if (loading && seasons.length === 0) return <div>Loading...</div>;

  return (
    <div className="p-6">
      <div className="flex justify-between items-center mb-6">
        <h1 className="text-2xl font-bold">Seasons</h1>
        <Link
          to="/agronomy/seasons/new"
          className="bg-blue-600 text-white px-4 py-2 rounded hover:bg-blue-700"
        >
          Add Season
        </Link>
      </div>

      <div className="bg-white rounded-lg shadow overflow-hidden">
        <table className="min-w-full divide-y divide-gray-200">
          <thead className="bg-gray-50">
            <tr>
              <th className="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">Name</th>
              <th className="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">Dates</th>
              <th className="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">Field / Crop</th>
              <th className="px-6 py-3 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">Actions</th>
            </tr>
          </thead>
          <tbody className="bg-white divide-y divide-gray-200">
            {seasons.map((season) => (
              <tr key={season.id}>
                <td className="px-6 py-4 whitespace-nowrap">
                  <Link to={`/agronomy/seasons/${season.id}`} className="text-blue-600 hover:text-blue-900 font-medium">
                    {season.name}
                  </Link>
                </td>
                <td className="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                  {season.start_date} - {season.end_date}
                </td>
                <td className="px-6 py-4 whitespace-nowrap text-sm text-gray-500">
                  Field: {season.field_id} / Crop: {season.crop_id}
                </td>
                <td className="px-6 py-4 whitespace-nowrap text-right text-sm font-medium">
                  <Link to={`/agronomy/seasons/${season.id}/edit`} className="text-indigo-600 hover:text-indigo-900 mr-4">
                    Edit
                  </Link>
                  <button
                    onClick={() => deleteSeason(season.id)}
                    className="text-red-600 hover:text-red-900"
                  >
                    Delete
                  </button>
                </td>
              </tr>
            ))}
            {seasons.length === 0 && (
              <tr>
                <td colSpan={4} className="px-6 py-4 text-center text-gray-500">
                  No seasons found.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};

export default SeasonList;
